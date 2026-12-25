//! Mesh object parser and geometry reconstruction for Unity 2022.3.5f1 trees.

use crate::reader::{Cursor, Result, UnityError};

#[derive(Clone, Debug, Default)]
pub struct SubMesh {
    pub first_byte: u32,
    pub index_count: u32,
    pub topology: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ChannelInfo {
    pub stream: u8,
    pub offset: u8,
    pub format: u8,
    pub dimension: u8,
}

#[derive(Clone, Debug, Default)]
pub struct PackedBitVector {
    pub num_items: u32,
    pub range: f32,
    pub start: f32,
    pub data: Vec<u8>,
    pub bit_size: u8,
}

#[derive(Clone, Debug, Default)]
pub struct CompressedMesh {
    pub vertices: PackedBitVector,
    pub uv: PackedBitVector,
    pub normals: PackedBitVector,
    pub tangents: PackedBitVector,
    pub weights: PackedBitVector,
    pub normal_signs: PackedBitVector,
    pub tangent_signs: PackedBitVector,
    pub float_colors: PackedBitVector,
    pub bone_indices: PackedBitVector,
    pub triangles: PackedBitVector,
    pub uv_info: u32,
}

#[derive(Clone, Debug, Default)]
pub struct StreamInfo {
    pub offset: u64,
    pub size: u32,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub submeshes: Vec<SubMesh>,
    pub index_format: i32,
    pub index_buffer: Vec<u8>,
    pub vertex_count: u32,
    pub channels: Vec<ChannelInfo>,
    pub vertex_data: Vec<u8>,
    pub compressed: CompressedMesh,
    pub stream_data: StreamInfo,
}

/// Reconstructed mesh geometry ready for HOK1 export.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

fn read_submeshes(c: &mut Cursor) -> Result<Vec<SubMesh>> {
    let count = c.i32()?;
    if count < 0 {
        return Err(UnityError::Invalid("negative submesh count".into()));
    }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let first_byte = c.u32()?;
        let index_count = c.u32()?;
        let topology = c.i32()?;
        c.skip(3 * 4 + 24)?; // baseVertex/firstVertex/vertexCount + localAABB
        out.push(SubMesh {
            first_byte,
            index_count,
            topology,
        });
    }
    c.align4()?;
    Ok(out)
}

fn read_blend_shapes(c: &mut Cursor) -> Result<()> {
    // vertices
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid(
            "negative blendshape vertex count".into(),
        ));
    }
    c.skip(n as usize * 40)?;
    c.align4()?;
    // shapes
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative blendshape count".into()));
    }
    for _ in 0..n {
        c.skip(4 + 4 + 1 + 1)?;
        c.align4()?;
    }
    // channels
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid(
            "negative blendshape channel count".into(),
        ));
    }
    for _ in 0..n {
        let _name = c.aligned_string()?;
        c.skip(4 + 4 + 4)?;
    }
    c.align4()?;
    // fullWeights
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative fullweights count".into()));
    }
    c.skip(n as usize * 4)?;
    c.align4()?;
    Ok(())
}

fn read_vertex_data(c: &mut Cursor) -> Result<(u32, Vec<ChannelInfo>, Vec<u8>)> {
    let vertex_count = c.u32()?;
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative channel count".into()));
    }
    let mut channels = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let stream = c.u8()?;
        let offset = c.u8()?;
        let format = c.u8()?;
        let dimension = c.u8()?;
        channels.push(ChannelInfo {
            stream,
            offset,
            format,
            dimension,
        });
    }
    c.align4()?;
    let data = c.byte_vec()?;
    c.align4()?;
    Ok((vertex_count, channels, data))
}

fn read_packed(c: &mut Cursor, with_range: bool) -> Result<PackedBitVector> {
    let num_items = c.u32()?;
    let (range, start) = if with_range {
        (c.f32()?, c.f32()?)
    } else {
        (0.0, 0.0)
    };
    let data = c.byte_vec()?;
    c.align4()?;
    let bit_size = c.u8()?;
    c.align4()?;
    Ok(PackedBitVector {
        num_items,
        range,
        start,
        data,
        bit_size,
    })
}

fn read_compressed_mesh(c: &mut Cursor) -> Result<CompressedMesh> {
    let vertices = read_packed(c, true)?;
    let uv = read_packed(c, true)?;
    let normals = read_packed(c, true)?;
    let tangents = read_packed(c, true)?;
    let weights = read_packed(c, false)?;
    let normal_signs = read_packed(c, false)?;
    let tangent_signs = read_packed(c, false)?;
    let float_colors = read_packed(c, true)?;
    let bone_indices = read_packed(c, false)?;
    let triangles = read_packed(c, false)?;
    let uv_info = c.u32()?;
    Ok(CompressedMesh {
        vertices,
        uv,
        normals,
        tangents,
        weights,
        normal_signs,
        tangent_signs,
        float_colors,
        bone_indices,
        triangles,
        uv_info,
    })
}

fn read_stream_info(c: &mut Cursor) -> Result<StreamInfo> {
    let offset = c.u64()?;
    let size = c.u32()?;
    let path = c.aligned_string()?;
    Ok(StreamInfo { offset, size, path })
}

/// Parse a Mesh object payload. Returns the mesh and the number of bytes read
/// (which should equal the object's `byte_size`).
pub fn parse_mesh(data: &[u8]) -> Result<(Mesh, usize)> {
    let mut c = Cursor::new(data);
    let name = c.aligned_string()?;
    let submeshes = read_submeshes(&mut c)?;
    read_blend_shapes(&mut c)?;
    // m_BindPose
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative bindpose count".into()));
    }
    c.skip(n as usize * 64)?;
    c.align4()?;
    // m_BoneNameHashes
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative bone hash count".into()));
    }
    c.skip(n as usize * 4)?;
    c.align4()?;
    // m_RootBoneNameHash
    c.skip(4)?;
    // m_BonesAABB
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative bones AABB count".into()));
    }
    c.skip(n as usize * 24)?;
    c.align4()?;
    // m_VariableBoneCountWeights.m_Data
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative variable bone weights".into()));
    }
    c.skip(n as usize * 4)?;
    c.align4()?;
    // compression flags + booleans
    c.skip(3)?; // m_MeshCompression, m_IsReadable, m_KeepVertices
    c.skip(1)?; // m_KeepIndices
    c.align4()?;
    let index_format = c.i32()?;
    let index_buffer = c.byte_vec()?;
    c.align4()?;
    let (vertex_count, channels, vertex_data) = read_vertex_data(&mut c)?;
    c.align4()?;
    let compressed = read_compressed_mesh(&mut c)?;
    // m_LocalAABB
    c.skip(24)?;
    // m_MeshUsageFlags, m_CookingOptions
    c.skip(8)?;
    // baked collision meshes
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative baked convex size".into()));
    }
    c.skip(n as usize)?;
    c.align4()?;
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative baked triangle size".into()));
    }
    c.skip(n as usize)?;
    c.align4()?;
    // m_MeshMetrics[0..2]
    c.skip(8)?;
    c.align4()?;
    let stream_data = read_stream_info(&mut c)?;
    let consumed = c.pos();
    Ok((
        Mesh {
            name,
            submeshes,
            index_format,
            index_buffer,
            vertex_count,
            channels,
            vertex_data,
            compressed,
            stream_data,
        },
        consumed,
    ))
}

pub fn unpack_ints_range(packed: &PackedBitVector, start: usize, count: usize) -> Vec<u64> {
    let bit_size = packed.bit_size as usize;
    if bit_size == 0 {
        return vec![0; count];
    }
    let mut out = Vec::with_capacity(count);
    let mut bit_pos = bit_size * start;
    let mut index_pos = bit_pos / 8;
    bit_pos %= 8;
    let mask: u64 = if bit_size >= 64 {
        u64::MAX
    } else {
        (1u64 << bit_size) - 1
    };
    for _ in 0..count {
        let mut bits = 0usize;
        let mut value: u64 = 0;
        while bits < bit_size {
            let byte = packed.data.get(index_pos).copied().unwrap_or(0) as u64;
            value |= (byte >> bit_pos) << bits;
            let num = (bit_size - bits).min(8 - bit_pos);
            bit_pos += num;
            bits += num;
            if bit_pos == 8 {
                index_pos += 1;
                bit_pos = 0;
            }
        }
        out.push(value & mask);
    }
    out
}

pub fn unpack_ints(packed: &PackedBitVector) -> Vec<u64> {
    unpack_ints_range(packed, 0, packed.num_items as usize)
}

pub fn unpack_floats_range(packed: &PackedBitVector, start: usize, count: usize) -> Vec<f64> {
    let bit_size = packed.bit_size as usize;
    if bit_size == 0 {
        return vec![packed.start as f64; count];
    }
    let scale = packed.range as f64 / ((1u64 << bit_size) - 1) as f64;
    let pstart = packed.start as f64;
    unpack_ints_range(packed, start, count)
        .into_iter()
        .map(|x| x as f64 * scale + pstart)
        .collect()
}

pub fn unpack_floats(packed: &PackedBitVector) -> Vec<f64> {
    unpack_floats_range(packed, 0, packed.num_items as usize)
}

fn half_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1f) as u32;
    let frac = (h & 0x3ff) as u32;
    let bits = if exp == 0 {
        if frac == 0 {
            sign << 31
        } else {
            let mut e = -1i32;
            let mut m = frac;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3ff;
            let exp32 = (127 - 15 + e + 1) as u32;
            (sign << 31) | (exp32 << 23) | (m << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xff << 23) | (frac << 13)
    } else {
        (sign << 31) | ((exp + 127 - 15) << 23) | (frac << 13)
    };
    f32::from_bits(bits)
}

fn component_size(format: u8) -> usize {
    match format {
        0 => 4,       // Float
        1 => 2,       // Float16
        2 | 3 => 1,   // UNorm8 / SNorm8
        4 | 5 => 2,   // UNorm16 / SNorm16
        6 | 7 => 1,   // UInt8 / SInt8
        8 | 9 => 2,   // UInt16 / SInt16
        10 | 11 => 4, // UInt32 / SInt32
        _ => 4,
    }
}

fn read_component(format: u8, bytes: &[u8]) -> f32 {
    match format {
        0 => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        1 => half_to_f32(u16::from_le_bytes([bytes[0], bytes[1]])),
        2 | 6 => bytes[0] as f32,
        3 | 7 => (bytes[0] as i8) as f32,
        4 | 8 => u16::from_le_bytes([bytes[0], bytes[1]]) as f32,
        5 | 9 => i16::from_le_bytes([bytes[0], bytes[1]]) as f32,
        10 => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
        11 => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
        _ => 0.0,
    }
}

struct Stream {
    offset: usize,
    stride: usize,
}

fn build_streams(channels: &[ChannelInfo], vertex_count: usize) -> Vec<Stream> {
    let stream_count = channels
        .iter()
        .map(|c| c.stream as usize + 1)
        .max()
        .unwrap_or(1);
    let mut streams = Vec::with_capacity(stream_count);
    let mut offset = 0usize;
    for s in 0..stream_count {
        let mut stride = 0usize;
        for ch in channels {
            if ch.stream as usize == s && ch.dimension > 0 {
                stride += (ch.dimension as usize & 0xf) * component_size(ch.format);
            }
        }
        streams.push(Stream { offset, stride });
        offset += vertex_count * stride;
        offset = (offset + 15) & !15usize;
    }
    streams
}

fn read_vertex_channel(
    data: &[u8],
    channels: &[ChannelInfo],
    streams: &[Stream],
    vertex_count: usize,
    chn: usize,
) -> Vec<Vec<f32>> {
    let Some(ch) = channels.get(chn) else {
        return Vec::new();
    };
    let dim = (ch.dimension & 0xf) as usize;
    if dim == 0 || ch.stream as usize >= streams.len() {
        return Vec::new();
    }
    let stream = &streams[ch.stream as usize];
    let csize = component_size(ch.format);

    let mut out = Vec::with_capacity(vertex_count);
    for i in 0..vertex_count {
        let base = stream.offset + ch.offset as usize + i * stream.stride;
        let mut vals = Vec::with_capacity(dim);
        for k in 0..dim {
            let off = base + k * csize;
            match data.get(off..off + csize) {
                Some(b) => vals.push(read_component(ch.format, b)),
                None => vals.push(0.0),
            }
        }
        out.push(vals);
    }
    out
}

fn normalize3(x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let len = (x * x + y * y + z * z).sqrt();
    if len > 0.00001 {
        (x / len, y / len, z / len)
    } else {
        (0.0, 0.0, 0.0)
    }
}

/// Reconstruct vertices, normals, UVs and triangle indices from a parsed mesh.
pub fn mesh_geometry(mesh: &Mesh) -> Result<Geometry> {
    let mut geo = Geometry::default();
    let mut indices: Vec<u32> = Vec::new();

    if !mesh.index_buffer.is_empty() {
        let use16 = mesh.index_format == 0;
        if use16 {
            for b in mesh.index_buffer.chunks_exact(2) {
                indices.push(u16::from_le_bytes([b[0], b[1]]) as u32);
            }
        } else {
            for b in mesh.index_buffer.chunks_exact(4) {
                indices.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
        }
    }

    // Uncompressed vertex data
    if mesh.vertex_count > 0 && !mesh.vertex_data.is_empty() {
        let vc = mesh.vertex_count as usize;
        let streams = build_streams(&mesh.channels, vc);
        let pos = read_vertex_channel(&mesh.vertex_data, &mesh.channels, &streams, vc, 0);
        geo.positions = pos
            .into_iter()
            .map(|v| {
                [
                    v.first().copied().unwrap_or(0.0),
                    v.get(1).copied().unwrap_or(0.0),
                    v.get(2).copied().unwrap_or(0.0),
                ]
            })
            .collect();
        let nrm = read_vertex_channel(&mesh.vertex_data, &mesh.channels, &streams, vc, 1);
        geo.normals = nrm
            .into_iter()
            .map(|v| {
                [
                    v.first().copied().unwrap_or(0.0),
                    v.get(1).copied().unwrap_or(0.0),
                    v.get(2).copied().unwrap_or(0.0),
                ]
            })
            .collect();
        let uv = read_vertex_channel(&mesh.vertex_data, &mesh.channels, &streams, vc, 4);
        geo.uvs = uv
            .into_iter()
            .map(|v| {
                [
                    v.first().copied().unwrap_or(0.0),
                    v.get(1).copied().unwrap_or(0.0),
                ]
            })
            .collect();
    }

    decompress_compressed_mesh(mesh, &mut geo, &mut indices);

    if !indices.is_empty() {
        geo.indices = collect_triangles(mesh, &indices)?;
    }
    Ok(geo)
}

fn decompress_compressed_mesh(mesh: &Mesh, geo: &mut Geometry, indices: &mut Vec<u32>) {
    let cm = &mesh.compressed;
    let vertex_count = (cm.vertices.num_items / 3) as usize;

    if cm.vertices.num_items > 0 {
        let vals = unpack_floats(&cm.vertices);
        geo.positions = vals
            .chunks_exact(3)
            .map(|v| [v[0] as f32, v[1] as f32, v[2] as f32])
            .collect();
        if geo.positions.len() > vertex_count {
            geo.positions.truncate(vertex_count);
        }
    }

    if cm.uv.num_items > 0 {
        if cm.uv_info != 0 {
            let mut uv_src_offset = 0usize;
            for ch in 0..8usize {
                let bits = (cm.uv_info >> (ch * 4)) & 0xf;
                if bits & 4 != 0 {
                    let uv_dim = 1 + (bits & 3) as usize;
                    if ch == 0 {
                        let vals =
                            unpack_floats_range(&cm.uv, uv_src_offset, vertex_count * uv_dim);
                        geo.uvs = vals
                            .chunks_exact(uv_dim)
                            .map(|v| [v[0] as f32, v.get(1).copied().unwrap_or(0.0) as f32])
                            .collect();
                    }
                    uv_src_offset = uv_dim * vertex_count;
                }
            }
        } else {
            let vals = unpack_floats_range(&cm.uv, 0, vertex_count * 2);
            geo.uvs = vals
                .chunks_exact(2)
                .map(|v| [v[0] as f32, v[1] as f32])
                .collect();
        }
    }

    if cm.normals.num_items > 0 {
        let data = unpack_floats(&cm.normals);
        let signs = unpack_ints(&cm.normal_signs);
        let mut normals = vec![[0.0f32; 3]; vertex_count];
        for i in 0..vertex_count {
            let (Some(n), Some(&sign)) = (data.get(i * 2..i * 2 + 2), signs.get(i)) else {
                break;
            };
            let (x, y) = (n[0], n[1]);
            let zsqr = 1.0 - x * x - y * y;
            let (nx, ny, nz) = if zsqr >= 0.0 {
                (x, y, zsqr.sqrt())
            } else {
                normalize3(x, y, 0.0)
            };
            normals[i] = [
                nx as f32,
                ny as f32,
                if sign == 0 { -nz } else { nz } as f32,
            ];
        }
        geo.normals = normals;
    }

    if cm.triangles.num_items > 0 {
        *indices = unpack_ints(&cm.triangles)
            .into_iter()
            .map(|v| v as u32)
            .collect();
    }
}

fn collect_triangles(mesh: &Mesh, indices: &[u32]) -> Result<Vec<u32>> {
    let use16 = mesh.index_format == 0;
    let mut out = Vec::new();
    for sm in &mesh.submeshes {
        let mut first = (sm.first_byte / 2) as usize;
        if !use16 {
            first /= 2;
        }
        let count = sm.index_count as usize;
        match sm.topology {
            0 => {
                // Triangles
                let mut i = first;
                while i < first + count && i + 3 <= indices.len() {
                    out.extend_from_slice(&indices[i..i + 3]);
                    i += 3;
                }
            }
            1 => {
                // TriangleStrip
                if count >= 2 {
                    for k in 0..count.saturating_sub(2) {
                        let i = first + k;
                        if i + 3 > indices.len() {
                            break;
                        }
                        let (a, b, c) = (indices[i], indices[i + 1], indices[i + 2]);
                        if a == b || a == c || b == c {
                            continue;
                        }
                        if k & 1 == 1 {
                            out.extend_from_slice(&[b, a, c]);
                        } else {
                            out.extend_from_slice(&[a, b, c]);
                        }
                    }
                }
            }
            2 => {
                // Quads
                let mut i = first;
                while i + 4 <= indices.len() && i + 4 <= first + count {
                    let (a, b, c, d) = (indices[i], indices[i + 1], indices[i + 2], indices[i + 3]);
                    out.extend_from_slice(&[a, b, c, a, c, d]);
                    i += 4;
                }
            }
            other => {
                return Err(UnityError::Invalid(format!(
                    "unsupported submesh topology {other}"
                )))
            }
        }
    }
    Ok(out)
}
