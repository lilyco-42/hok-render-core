//! Pure-Rust port of `tools/hok_extract.py`: extract HOK1 meshes, ASTC textures
//! and a `manifest.json` model directory from a QtsVFSCache package.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use hok_core::{Aabb, MeshData, Vec2, Vec3, Vertex};
use hok_format::{write_hok1, write_png_rgba};
use hok_qts::{classify, decode_entry, parse as parse_qts, qhash, PayloadKind, QtsChunk};
use hok_unity::{
    astc_block_size, decode_astc, mesh_geometry, parse_mesh, parse_serialized_file,
    parse_texture2d, Mesh,
};

pub struct ExtractArgs {
    pub package: PathBuf,
    pub output: PathBuf,
    pub filter: String,
    pub all_textures: bool,
    pub axis: String,
    pub name: String,
}

#[derive(Clone)]
struct TexMeta {
    format: i32,
    width: u32,
    height: u32,
    path: String,
    offset: u64,
    size: u32,
}

struct EntryRef {
    fid: u64,
    db: usize,
    chunks: Vec<QtsChunk>,
}

const SEMANTIC: [&str; 18] = [
    "body", "face", "hair", "weapon", "yifu", "pifeng", "qunzi", "chongwu", "eye", "hongyi",
    "xiukou", "huli", "lanhuli", "lvhuli", "shou", "tou", "zhuang", "head",
];

const BAD_TOKENS: [&str; 12] = [
    "mask",
    "normal",
    "rma",
    "rgb",
    "ao",
    "depth",
    "noise",
    "glow",
    "goubianmask",
    "goubian",
    "_n_",
    "_e_",
];

fn sanitize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_bad = false;
    for ch in name.chars() {
        if matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !in_bad {
                out.push('_');
                in_bad = true;
            }
        } else {
            out.push(ch);
            in_bad = false;
        }
    }
    out
}

fn has_token(tl: &str, token: &str) -> bool {
    if token.len() > 2 {
        return tl.contains(token);
    }
    tl.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| t == token)
}

fn pick_texture(mesh_name: &str, tex_names: &[String]) -> Option<String> {
    let low = mesh_name.to_ascii_lowercase();
    let want: Vec<&str> = SEMANTIC
        .iter()
        .copied()
        .filter(|w| low.contains(w))
        .collect();
    let mut best: Option<String> = None;
    let mut best_score: i32 = -1;
    for t in tex_names {
        let tl = t.to_ascii_lowercase();
        let mut score: i32 = 0;
        for w in &want {
            if tl.contains(w) {
                score += 60;
            }
        }
        for w in SEMANTIC {
            if tl.contains(w) && !low.contains(w) {
                score -= 60;
            }
        }
        let bad = BAD_TOKENS.iter().any(|tok| has_token(&tl, tok));
        if bad && !low.contains("mask") {
            score -= 40;
        }
        if tl.contains("_d_") || tl.ends_with("_d") || tl.contains("_d_lod") {
            score += 25;
        }
        if tl.contains("_show") {
            score += 5;
        }
        let a: String = low.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let b: String = tl.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let mut n = 0i32;
        for (ca, cb) in a.chars().zip(b.chars()) {
            if ca != cb {
                break;
            }
            n += 1;
        }
        score += n.min(40);
        if score > best_score {
            best_score = score;
            best = Some(t.clone());
        }
    }
    if best_score > 20 {
        best
    } else {
        None
    }
}

fn collect_dbs(path: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if path.is_file() {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let base = strip_numeric_suffix(stem);
        let prefix = format!("{base}.db");
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name == prefix
                    || (name.starts_with(&format!("{base}_")) && name.ends_with(".db"))
                {
                    out.push(e.path());
                }
            }
        }
    } else if let Ok(rd) = fs::read_dir(path) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".db") {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn strip_numeric_suffix(stem: &str) -> String {
    let bytes = stem.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i < bytes.len() && i > 0 && bytes[i - 1] == b'_' {
        stem[..i - 1].to_string()
    } else {
        stem.to_string()
    }
}

#[derive(serde::Serialize)]
struct ManifestOut {
    name: String,
    meshes: Vec<ManifestMesh>,
}

#[derive(serde::Serialize)]
struct ManifestMesh {
    name: String,
    file: String,
    texture: String,
    vcount: usize,
    tcount: usize,
}

fn axis_transform(axis: &str, p: [f32; 3], n: [f32; 3], uv: [f32; 2]) -> (Vec3, Vec3, Vec2) {
    match axis {
        "zup" => (
            Vec3::new(p[0], p[2], -p[1]),
            Vec3::new(n[0], n[2], -n[1]),
            Vec2::new(uv[0], uv[1]),
        ),
        "yup_posz" => (
            Vec3::new(p[0], p[1], p[2]),
            Vec3::new(n[0], n[1], n[2]),
            Vec2::new(uv[0], uv[1]),
        ),
        _ => (
            Vec3::new(p[0], p[1], -p[2]),
            Vec3::new(n[0], n[1], -n[2]),
            Vec2::new(uv[0], uv[1]),
        ),
    }
}

fn write_mesh(
    out_dir: &Path,
    name: &str,
    mesh: &Mesh,
    axis: &str,
) -> Result<(String, String, usize, usize), String> {
    let geo = mesh_geometry(mesh).map_err(|e| e.to_string())?;
    let vcount = geo.positions.len();
    if vcount == 0 || geo.indices.is_empty() {
        return Err(format!("mesh {name} has no geometry"));
    }
    let mut vertices = Vec::with_capacity(vcount);
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for k in 0..vcount {
        let p = geo.positions[k];
        let n = geo.normals.get(k).copied().unwrap_or([0.0, 0.0, 1.0]);
        let uv = geo.uvs.get(k).copied().unwrap_or([0.0, 0.0]);
        let (position, normal, uv) = axis_transform(axis, p, n, uv);
        min = min.min(position);
        max = max.max(position);
        vertices.push(Vertex {
            position,
            normal,
            uv,
        });
    }
    let mesh_data = MeshData {
        name: name.to_string(),
        vertices,
        indices: geo.indices.clone(),
        bounds: Aabb { min, max },
    };
    let bytes = write_hok1(&mesh_data);
    let safe = sanitize(name);
    let file = format!("meshes/{safe}.hok");
    let path = out_dir.join(&file);
    fs::write(&path, bytes).map_err(|e| format!("write {}: {e}", path.display()))?;
    let tcount = geo.indices.len() / 3;
    Ok((file, safe, vcount, tcount))
}

pub fn run(args: ExtractArgs) -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let out_dir = args.output.clone();
    fs::create_dir_all(out_dir.join("meshes"))?;
    fs::create_dir_all(out_dir.join("textures"))?;

    let db_files = collect_dbs(&args.package);
    if db_files.is_empty() {
        return Err("no .db files found".into());
    }
    println!("[extract] packages: {} db files", db_files.len());

    let mut dbs: Vec<Vec<u8>> = Vec::with_capacity(db_files.len());
    let mut entries: Vec<EntryRef> = Vec::new();
    let mut entry_index: HashMap<u64, usize> = HashMap::new();
    let mut entry_src: Vec<usize> = Vec::new();
    for (db_idx, db_path) in db_files.iter().enumerate() {
        let bytes = fs::read(db_path)?;
        let vfs = parse_qts(&bytes)?;
        let mut n = 0usize;
        for (fid, chunks) in &vfs.entries {
            n += 1;
            let total: usize = chunks.iter().map(|c| c.dsize).sum();
            if let Some(&idx) = entry_index.get(fid) {
                let prev: usize = entries[idx].chunks.iter().map(|c| c.dsize).sum();
                if total > prev {
                    entries[idx].chunks = chunks.clone();
                    entries[idx].db = db_idx;
                }
            } else {
                let idx = entries.len();
                entry_index.insert(*fid, idx);
                entries.push(EntryRef {
                    fid: *fid,
                    db: db_idx,
                    chunks: chunks.clone(),
                });
                entry_src.push(db_idx);
            }
        }
        println!(
            "  {}: {} entries",
            db_path.file_name().unwrap_or_default().to_string_lossy(),
            n
        );
        dbs.push(bytes);
    }
    println!(
        "[extract] total entries {} ({:.1}s)",
        entries.len(),
        t0.elapsed().as_secs_f32()
    );

    let oodle = hok_qts::find_unoodle();
    let decode_fid = |fid: u64,
                      entries: &[EntryRef],
                      entry_index: &HashMap<u64, usize>,
                      dbs: &[Vec<u8>]|
     -> Result<Vec<u8>, String> {
        let idx = *entry_index.get(&fid).ok_or("entry not found")?;
        let e = &entries[idx];
        let (data, _) =
            decode_entry(&dbs[e.db], &e.chunks, oodle.as_deref()).map_err(|x| x.to_string())?;
        Ok(data)
    };

    // Pass 1: locate serialized files, meshes and texture metadata.
    let mut meshes: Vec<(String, Mesh)> = Vec::new();
    let mut tex_meta: HashMap<String, TexMeta> = HashMap::new();
    let mut tex_order: Vec<String> = Vec::new();
    let mut sf_count = 0usize;
    for (i, e) in entries.iter().enumerate() {
        if i > 0 && i % 500 == 0 {
            println!(
                "  decoding {}/{} ({:.1}s)",
                i,
                entries.len(),
                t0.elapsed().as_secs_f32()
            );
        }
        let (data, _) = match decode_entry(&dbs[e.db], &e.chunks, oodle.as_deref()) {
            Ok(v) => v,
            Err(err) => {
                println!("  skip entry {:x}: {err}", e.fid);
                continue;
            }
        };
        if !matches!(classify(&data), PayloadKind::SerializedFile(_)) {
            continue;
        }
        sf_count += 1;
        let sf = match parse_serialized_file(&data) {
            Ok(sf) => sf,
            Err(_) => continue,
        };
        for obj in &sf.objects {
            let Ok(obj_data) = obj.data(&data) else {
                continue;
            };
            if obj.class_id == 43 {
                let Ok((mesh, _)) = parse_mesh(obj_data) else {
                    continue;
                };
                if !args.filter.is_empty()
                    && !mesh
                        .name
                        .to_ascii_lowercase()
                        .contains(&args.filter.to_ascii_lowercase())
                {
                    continue;
                }
                meshes.push((mesh.name.clone(), mesh));
            } else if obj.class_id == 28 {
                let Ok((tex, _)) = parse_texture2d(obj_data) else {
                    continue;
                };
                if tex.stream.path.is_empty() {
                    continue;
                }
                let meta = TexMeta {
                    format: tex.format,
                    width: tex.width,
                    height: tex.height,
                    path: tex.stream.path.clone(),
                    offset: tex.stream.offset,
                    size: tex.stream.size,
                };
                if !tex_meta.contains_key(&tex.name) {
                    tex_order.push(tex.name.clone());
                }
                tex_meta.insert(tex.name, meta);
            }
        }
    }
    println!(
        "[extract] serialized files {}, meshes {}, textures {} ({:.1}s)",
        sf_count,
        meshes.len(),
        tex_order.len(),
        t0.elapsed().as_secs_f32()
    );

    // Pass 2: export meshes / build manifest.
    let model_name = if !args.name.is_empty() {
        args.name.clone()
    } else if !args.filter.is_empty() {
        args.filter.clone()
    } else {
        out_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    let mut manifest = ManifestOut {
        name: model_name,
        meshes: Vec::new(),
    };
    let mut needed_tex: HashSet<String> = HashSet::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    for (name, mesh) in &meshes {
        let safe = sanitize(name);
        if seen_names.contains(&safe) {
            continue;
        }
        let tex = pick_texture(name, &tex_order);
        if let Some(t) = &tex {
            needed_tex.insert(t.clone());
        }
        match write_mesh(&out_dir, name, mesh, &args.axis) {
            Ok((file, safe, vcount, tcount)) => {
                seen_names.insert(safe);
                let tex_path = tex
                    .as_ref()
                    .map(|t| format!("textures/{}.png", sanitize(t)))
                    .unwrap_or_default();
                println!("  mesh {name} v={vcount} t={tcount} tex={tex:?}");
                manifest.meshes.push(ManifestMesh {
                    name: name.clone(),
                    file,
                    texture: tex_path,
                    vcount,
                    tcount,
                });
            }
            Err(err) => println!("  mesh fail {name}: {err}"),
        }
    }

    // Pass 3: export textures.
    let export_tex: Vec<String> = if args.all_textures {
        let mut v = tex_order.clone();
        v.sort();
        v
    } else {
        let mut v: Vec<String> = needed_tex.into_iter().collect();
        v.sort();
        v
    };
    let mut payload_cache: HashMap<u64, Vec<u8>> = HashMap::new();
    let mut ok_tex = 0usize;
    for name in &export_tex {
        let meta = &tex_meta[name];
        let result = (|| -> Result<(), String> {
            let fid = qhash(&meta.path);
            if entry_index.get(&fid).is_none() {
                return Err(format!("stream entry not found: {}", meta.path));
            }
            if !payload_cache.contains_key(&fid) {
                let payload = decode_fid(fid, &entries, &entry_index, &dbs)?;
                payload_cache.insert(fid, payload);
            }
            let payload = &payload_cache[&fid];
            let start = meta.offset as usize;
            let end = start.checked_add(meta.size as usize).ok_or("overflow")?;
            let raw = payload.get(start..end).ok_or("stream data out of range")?;
            let (bw, bh) = astc_block_size(meta.format)
                .ok_or_else(|| format!("unsupported texture format {}", meta.format))?;
            let rgba =
                decode_astc(raw, meta.width, meta.height, bw, bh).map_err(|e| e.to_string())?;
            // Mirror the reference PIL path, which flips the decoded image
            // top-to-bottom.
            let w = meta.width as usize;
            let h = meta.height as usize;
            let mut out = vec![0u8; rgba.len()];
            for y in 0..h {
                let src_row = (h - 1 - y) * w * 4;
                let dst_row = y * w * 4;
                for x in 0..w {
                    let s = src_row + x * 4;
                    let d = dst_row + x * 4;
                    out[d] = rgba[s];
                    out[d + 1] = rgba[s + 1];
                    out[d + 2] = rgba[s + 2];
                    out[d + 3] = rgba[s + 3];
                }
            }
            let path = out_dir
                .join("textures")
                .join(format!("{}.png", sanitize(name)));
            write_png_rgba(&path, meta.width, meta.height, &out).map_err(|e| e.to_string())?;
            Ok(())
        })();
        match result {
            Ok(()) => ok_tex += 1,
            Err(e) => println!("  texture fail {name}: {e}"),
        }
    }

    let manifest_path = out_dir.join("manifest.json");
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    println!(
        "[extract] done: {} meshes, {} textures -> {} ({:.1}s)",
        manifest.meshes.len(),
        ok_tex,
        out_dir.display(),
        t0.elapsed().as_secs_f32()
    );
    Ok(())
}
