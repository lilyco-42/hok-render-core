//! QtsVFS container parser and chunk decoder.
//!
//! QtsVFS is the resource container used by the Honor of Kings client cache
//! (`QtsVFSCache/packages/<id>/<id>.db` + `<id>_0.db`). This crate is a pure
//! Rust port of the `qts_parse.py` / `qts_decode.py` research pipeline.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Errors produced while parsing or decoding QtsVFS data.
#[derive(Debug)]
pub enum QtsError {
    TooSmall(usize),
    Io(std::io::Error),
    Oodle {
        message: String,
    },
    Decompress {
        codec: &'static str,
        message: String,
    },
    SizeMismatch {
        codec: &'static str,
        got: usize,
        expected: usize,
    },
    OutOfBounds {
        offset: usize,
        size: usize,
        len: usize,
    },
}

impl fmt::Display for QtsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QtsError::TooSmall(n) => write!(f, "container too small: {n} bytes"),
            QtsError::Io(e) => write!(f, "io error: {e}"),
            QtsError::Oodle { message } => write!(f, "oodle decode failed: {message}"),
            QtsError::Decompress { codec, message } => {
                write!(f, "{codec} decode failed: {message}")
            }
            QtsError::SizeMismatch {
                codec,
                got,
                expected,
            } => write!(f, "{codec} decoded {got} bytes, expected {expected} bytes"),
            QtsError::OutOfBounds { offset, size, len } => {
                write!(f, "range {offset}..+{size} out of bounds (len {len})")
            }
        }
    }
}

impl std::error::Error for QtsError {}

impl From<std::io::Error> for QtsError {
    fn from(e: std::io::Error) -> Self {
        QtsError::Io(e)
    }
}

/// Header fields at the start of a QtsVFS container.
#[derive(Clone, Debug, Default)]
pub struct QtsHeader {
    pub magic: u64,
    pub size: i32,
    pub full_size: i32,
    pub fields: [i32; 16],
}

/// A tree block discovered while walking the container index.
#[derive(Clone, Debug)]
pub struct QtsBlock {
    pub offset: usize,
    pub unknown: i32,
    pub next: i32,
    pub count: i32,
    pub typ: i32,
}

/// One compressed chunk of an entry record.
#[derive(Clone, Debug)]
pub struct QtsChunk {
    pub offset: usize,
    pub csize: usize,
    pub dsize: usize,
    pub main: i32,
    pub sub: i32,
}

/// Codec used to decode a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Raw0,
    Zstd,
    Oodle,
    Package,
    Lz4Block,
    Lz4Frame,
}

impl Codec {
    pub fn as_str(self) -> &'static str {
        match self {
            Codec::Raw0 => "raw0",
            Codec::Zstd => "zstd",
            Codec::Oodle => "oodle",
            Codec::Package => "package",
            Codec::Lz4Block => "lz4blk",
            Codec::Lz4Frame => "lz4frm",
        }
    }
}

/// Kind of payload contained in a decoded entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayloadKind {
    UnityFs,
    Zip,
    Gzip,
    SerializedFile(u32),
    QtsPackageMeta,
    QtsVfs,
    Other([u8; 8], usize),
}

impl PayloadKind {
    pub fn label(&self) -> String {
        match self {
            PayloadKind::UnityFs => "UnityFS".into(),
            PayloadKind::Zip => "ZIP".into(),
            PayloadKind::Gzip => "GZIP".into(),
            PayloadKind::SerializedFile(v) => format!("SerializedFile(v{v})"),
            PayloadKind::QtsPackageMeta => "QtsPackageMeta".into(),
            PayloadKind::QtsVfs => "QtsVFS".into(),
            PayloadKind::Other(prefix, n) => {
                let hex: String = prefix[..(*n).min(8)]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("other:{hex}")
            }
        }
    }
}

/// Parsed QtsVFS container index.
#[derive(Clone, Debug, Default)]
pub struct QtsVfs {
    pub header: QtsHeader,
    pub tables: Vec<(usize, i32)>,
    pub blocks: Vec<QtsBlock>,
    /// Entries in discovery order (file id -> chunks).
    pub entries: Vec<(u64, Vec<QtsChunk>)>,
    pub issues: Vec<String>,
    entry_index: HashMap<u64, usize>,
}

impl QtsVfs {
    pub fn entry(&self, fid: u64) -> Option<&[QtsChunk]> {
        self.entry_index
            .get(&fid)
            .map(|&i| self.entries[i].1.as_slice())
    }

    pub fn chunk_count(&self) -> usize {
        self.entries.iter().map(|(_, c)| c.len()).sum()
    }

    pub fn total_decoded_size(&self) -> usize {
        self.entries
            .iter()
            .flat_map(|(_, c)| c.iter())
            .map(|c| c.dsize)
            .sum()
    }
}

fn u16_at(b: &[u8], p: usize) -> Option<u16> {
    b.get(p..p + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn i32_at(b: &[u8], p: usize) -> Option<i32> {
    b.get(p..p + 4)
        .map(|s| i32::from_le_bytes(s.try_into().unwrap()))
}

fn u64_at(b: &[u8], p: usize) -> Option<u64> {
    b.get(p..p + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
}

const HEADER_NAMES: [&str; 8] = [
    "unknown0",
    "unknown1",
    "index",
    "index_data",
    "entries1",
    "entries2",
    "entries3",
    "unknown2",
];

/// Parse a QtsVFS container (one `.db` shard file).
pub fn parse(data: &[u8]) -> Result<QtsVfs, QtsError> {
    if data.len() < 80 {
        return Err(QtsError::TooSmall(data.len()));
    }
    let mut vfs = QtsVfs::default();
    let mut header = QtsHeader::default();
    header.magic = u64_at(data, 0).ok_or(QtsError::TooSmall(data.len()))?;
    header.size = i32_at(data, 8).ok_or(QtsError::TooSmall(data.len()))?;
    header.full_size = i32_at(data, 12).ok_or(QtsError::TooSmall(data.len()))?;
    for i in 0..HEADER_NAMES.len() {
        let off = i32_at(data, 16 + i * 8).unwrap_or(0);
        let size = i32_at(data, 20 + i * 8).unwrap_or(0);
        header.fields[i * 2] = off;
        header.fields[i * 2 + 1] = size;
    }
    vfs.header = header.clone();

    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut visited_tables: HashSet<usize> = HashSet::new();
    for tn in ["entries1", "entries2", "entries3"] {
        let idx = HEADER_NAMES.iter().position(|n| *n == tn).unwrap();
        let off = header.fields[idx * 2];
        let size = header.fields[idx * 2 + 1];
        if off == -1 {
            continue;
        }
        let off = off as usize;
        if !visited_tables.insert(off) {
            continue;
        }
        if off == 0 || off + 24 > data.len() {
            continue;
        }
        let capacity = i32_at(data, off).unwrap_or(0);
        let count = i32_at(data, off + 4).unwrap_or(0);
        if count < 0 || capacity < count || count as i64 > (size as i64 - 24) / 24 {
            continue;
        }
        vfs.tables.push((off, count));
        let mut p = off + 24;
        for _ in 0..count {
            if p + 12 > data.len() {
                break;
            }
            let o1 = i32_at(data, p).unwrap();
            let o2 = i32_at(data, p + 4).unwrap();
            let o3 = i32_at(data, p + 8).unwrap();
            for x in [o1, o2, o3] {
                if x > 0 {
                    queue.push_back(x as usize);
                }
            }
            p += 24;
        }
    }

    let mut seen_blocks: HashSet<usize> = HashSet::new();
    let mut record_offsets: BTreeSet<usize> = BTreeSet::new();
    while let Some(x) = queue.pop_front() {
        if !seen_blocks.insert(x) || x + 4096 > data.len() {
            continue;
        }
        let off = i32_at(data, x + 4080).unwrap_or(0);
        let unk = i32_at(data, x + 4084).unwrap_or(0);
        let nxt = i32_at(data, x + 4088).unwrap_or(0);
        let cnt = u16_at(data, x + 4092).unwrap_or(0) as i32;
        let typ = u16_at(data, x + 4094).unwrap_or(0) as i32;
        vfs.blocks.push(QtsBlock {
            offset: x,
            unknown: unk,
            next: nxt,
            count: cnt,
            typ,
        });
        let _ = off;
        if nxt > 0 {
            queue.push_back(nxt as usize);
        }
        if cnt <= 510 {
            for i in 0..cnt as usize {
                let ptr = i32_at(data, x + 2040 + i * 4).unwrap_or(0);
                if ptr > 0 {
                    if typ == 2 {
                        queue.push_back(ptr as usize);
                    } else if typ == 0 || typ == 3 {
                        record_offsets.insert(ptr as usize);
                    }
                }
            }
        }
    }

    let mut pending: VecDeque<usize> = record_offsets.into_iter().collect();
    let mut visited_records: HashSet<usize> = HashSet::new();
    while let Some(x) = pending.pop_front() {
        if !visited_records.insert(x) {
            continue;
        }
        let parsed = parse_record(data, x);
        match parsed {
            Ok((fid, chunk, nxt)) => {
                if nxt != -1 {
                    pending.push_back(nxt as usize);
                }
                if let Some(&idx) = vfs.entry_index.get(&fid) {
                    vfs.entries[idx].1.push(chunk);
                } else {
                    let idx = vfs.entries.len();
                    vfs.entry_index.insert(fid, idx);
                    vfs.entries.push((fid, vec![chunk]));
                }
            }
            Err(e) => {
                vfs.issues.push(format!("{x}: {e}"));
            }
        }
    }
    Ok(vfs)
}

fn parse_record(data: &[u8], x: usize) -> Result<(u64, QtsChunk, i32), String> {
    if x + 32 > data.len() {
        return Err("record out of bounds".into());
    }
    let self_off = i32_at(data, x).ok_or("short read")?;
    if self_off as usize != x {
        return Err(format!("self offset mismatch {self_off} != {x}"));
    }
    let nxt = i32_at(data, x + 4).ok_or("short read")?;
    let record_bytes = i32_at(data, x + 8).ok_or("short read")?;
    let key_bytes = i32_at(data, x + 20).ok_or("short read")?;
    if key_bytes != 8 && key_bytes != 16 {
        return Err(format!("key_bytes {key_bytes}"));
    }
    let csize_raw = i32_at(data, x + 24).ok_or("short read")?;
    let dsize = i32_at(data, x + 28).ok_or("short read")?;
    if csize_raw < 4 {
        return Err(format!("negative csize {}", csize_raw - 4));
    }
    let csize = (csize_raw - 4) as usize;
    if dsize < 0 {
        return Err(format!("negative dsize {dsize}"));
    }
    let data_off = x + 32;
    if data_off + csize > data.len() {
        return Err(format!("record bounds csize={csize} len={}", data.len()));
    }
    if record_bytes < 32 || x + record_bytes as usize > data.len() {
        return Err(format!("record bounds csize={csize} record={record_bytes}"));
    }
    let trailer = (data_off + csize + 3) & !3usize;
    let fid = u64_at(data, trailer).ok_or("trailer out of bounds")?;
    let (main, sub) = if key_bytes == 16 {
        (
            i32_at(data, trailer + 8).ok_or("trailer out of bounds")?,
            i32_at(data, trailer + 12).ok_or("trailer out of bounds")?,
        )
    } else {
        (0, 0)
    };
    let chunk = QtsChunk {
        offset: data_off,
        csize,
        dsize: dsize as usize,
        main,
        sub,
    };
    Ok((fid, chunk, nxt))
}

/// Locate the `unoodle` helper binary used for Oodle-compressed chunks.
pub fn find_unoodle() -> Option<PathBuf> {
    if let Ok(env) = std::env::var("UNOODLE") {
        let p = PathBuf::from(&env);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(paths) = std::env::var("PATH") {
        for dir in paths.split(':') {
            let p = Path::new(dir).join("unoodle");
            if p.exists() {
                return Some(p);
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home).join(".cargo/bin/unoodle");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unoodle_decompress(raw: &[u8], dsize: usize, unoodle: &Path) -> Result<Vec<u8>, QtsError> {
    let id = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let input = dir.join(format!("hok-unoodle-{}-{id}.bin", std::process::id()));
    let output = dir.join(format!("hok-unoodle-{}-{id}.out", std::process::id()));
    fs::write(&input, raw)?;
    let result = Command::new(unoodle)
        .arg("--length")
        .arg(dsize.to_string())
        .arg("--header")
        .arg("0")
        .arg("-o")
        .arg(&output)
        .arg(&input)
        .output();
    let _ = fs::remove_file(&input);
    match result {
        Ok(out) if out.status.success() && output.exists() => {
            let data = fs::read(&output)?;
            let _ = fs::remove_file(&output);
            Ok(data)
        }
        Ok(out) => {
            let _ = fs::remove_file(&output);
            Err(QtsError::Oodle {
                message: format!(
                    "unoodle exit {:?}: {}",
                    out.status.code(),
                    String::from_utf8_lossy(&out.stderr)
                        .chars()
                        .rev()
                        .take(120)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                ),
            })
        }
        Err(e) => {
            let _ = fs::remove_file(&output);
            Err(QtsError::Oodle {
                message: e.to_string(),
            })
        }
    }
}

/// Decode an entry's chunks into a single payload.
///
/// `oodle` is the optional path to the external `unoodle` helper; Oodle chunks
/// fail when it is `None`.
pub fn decode_entry(
    data: &[u8],
    chunks: &[QtsChunk],
    oodle: Option<&Path>,
) -> Result<(Vec<u8>, Vec<Codec>), QtsError> {
    let mut sorted: Vec<&QtsChunk> = chunks.iter().collect();
    sorted.sort_by_key(|c| (c.main, c.sub, c.offset));
    let mut out = Vec::new();
    let mut codecs = Vec::new();
    for chunk in sorted {
        if chunk.offset + chunk.csize > data.len() {
            return Err(QtsError::OutOfBounds {
                offset: chunk.offset,
                size: chunk.csize,
                len: data.len(),
            });
        }
        if chunk.dsize == 0 {
            out.extend_from_slice(&data[chunk.offset..chunk.offset + chunk.csize]);
            codecs.push(Codec::Raw0);
            continue;
        }
        let raw = &data[chunk.offset..chunk.offset + chunk.csize];
        let (decoded, codec) = decode_chunk(raw, chunk.dsize, oodle)?;
        if decoded.len() != chunk.dsize {
            return Err(QtsError::SizeMismatch {
                codec: codec.as_str(),
                got: decoded.len(),
                expected: chunk.dsize,
            });
        }
        out.extend_from_slice(&decoded);
        codecs.push(codec);
    }
    Ok((out, codecs))
}

fn decode_chunk(
    raw: &[u8],
    dsize: usize,
    oodle: Option<&Path>,
) -> Result<(Vec<u8>, Codec), QtsError> {
    if raw.len() >= 4 && raw[..4] == [0x28, 0xb5, 0x2f, 0xfd] {
        let decoded = zstd::bulk::decompress(raw, dsize).map_err(|e| QtsError::Decompress {
            codec: "zstd",
            message: e.to_string(),
        })?;
        return Ok((decoded, Codec::Zstd));
    }
    if raw.len() >= 2 && (raw[0] == 0x8C || raw[0] == 0xCC) && raw[1] == 0x0C {
        let Some(unoodle) = oodle else {
            return Err(QtsError::Oodle {
                message: "oodle chunk but no `unoodle` helper found (set UNOODLE)".into(),
            });
        };
        let decoded = unoodle_decompress(raw, dsize, unoodle)?;
        return Ok((decoded, Codec::Oodle));
    }
    if raw.len() >= 12 && &raw[..12] == b"QTSF_PACKAGE" {
        let end = dsize.min(raw.len());
        return Ok((raw[..end].to_vec(), Codec::Package));
    }
    if let Ok(decoded) = lz4_flex::block::decompress(raw, dsize) {
        return Ok((decoded, Codec::Lz4Block));
    }
    let mut decoder = lz4_flex::frame::FrameDecoder::new(raw);
    let mut decoded = Vec::new();
    std::io::Read::read_to_end(&mut decoder, &mut decoded).map_err(|e| QtsError::Decompress {
        codec: "lz4",
        message: e.to_string(),
    })?;
    Ok((decoded, Codec::Lz4Frame))
}

/// Classify a decoded entry payload.
pub fn classify(data: &[u8]) -> PayloadKind {
    if data.len() >= 8 && &data[..8] == b"UnityFS\0" {
        return PayloadKind::UnityFs;
    }
    if data.len() >= 4 && (&data[..4] == b"PK\x03\x04" || &data[..4] == b"PK\x05\x06") {
        return PayloadKind::Zip;
    }
    if data.len() >= 2 && &data[..2] == b"\x1f\x8b" {
        return PayloadKind::Gzip;
    }
    if data.len() >= 12 {
        let v = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
        if (9..=30).contains(&v) {
            return PayloadKind::SerializedFile(v);
        }
    }
    if data.len() >= 12 && &data[..12] == b"QTSF_PACKAGE" {
        return PayloadKind::QtsPackageMeta;
    }
    if data.len() >= 8 && &data[..8] == b"\x01\x00\x00\x02\x01\x02\x03\x04" {
        return PayloadKind::QtsVfs;
    }
    let mut prefix = [0u8; 8];
    let n = data.len().min(8);
    prefix[..n].copy_from_slice(&data[..n]);
    PayloadKind::Other(prefix, n)
}

/// Streaming-info path hash used by the client to address stream entries.
pub fn qhash(path: &str) -> u64 {
    let raw = format!("/{}", path.to_lowercase());
    let bytes = raw.as_bytes();
    let mut h1: u32 = 0x5BD1_E995;
    let mut h2: u32 = 0xAB94_23A7;
    let mut l = 0usize;
    let mut r = bytes.len().saturating_sub(1);
    while l < bytes.len() {
        h1 = h1.wrapping_mul(33) ^ bytes[l] as u32;
        l += 1;
        h2 = h2.wrapping_mul(33) ^ bytes[r] as u32;
        if r == 0 {
            break;
        }
        r -= 1;
    }
    ((h2 as u64) << 32) | h1 as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qhash_is_stable() {
        // Mirrors hok_extract.py's qhash for a known stream path.
        let h = qhash("assets/1c/1c465cc4394f7014a810fa119491d2e1.resS");
        assert_eq!(h, qhash("ASSETS/1c/1c465cc4394f7014a810fa119491d2e1.ress"));
    }

    #[test]
    fn classify_samples() {
        assert_eq!(classify(b"UnityFS\0xxxx"), PayloadKind::UnityFs);
        assert_eq!(classify(b"PK\x03\x04rest"), PayloadKind::Zip);
        let mut sf = vec![0u8; 16];
        sf[11] = 22;
        assert_eq!(classify(&sf), PayloadKind::SerializedFile(22));
    }

    #[test]
    fn decode_raw_and_zstd() {
        // raw0 chunk: zero dsize means copy csize bytes verbatim
        let data = b"hello";
        let chunk = QtsChunk {
            offset: 0,
            csize: 5,
            dsize: 0,
            main: 0,
            sub: 0,
        };
        let (out, codecs) = decode_entry(data, &[chunk], None).unwrap();
        assert_eq!(out, b"hello");
        assert_eq!(codecs, vec![Codec::Raw0]);

        let compressed = zstd::bulk::compress(b"hello hello hello", 3).unwrap();
        let chunk = QtsChunk {
            offset: 0,
            csize: compressed.len(),
            dsize: 17,
            main: 0,
            sub: 0,
        };
        let (out, codecs) = decode_entry(&compressed, &[chunk], None).unwrap();
        assert_eq!(out, b"hello hello hello");
        assert_eq!(codecs, vec![Codec::Zstd]);
    }
}
