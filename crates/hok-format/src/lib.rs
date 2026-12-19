//! File formats consumed by hok-core.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use hok_core::{Aabb, AssetStore, Material, MeshData, Model, Node, Texture, Transform, Vertex};
use hok_core::{Vec2, Vec3};
use serde::Deserialize;

#[derive(Debug)]
pub enum FormatError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Png(png::DecodingError),
    PngEncode(png::EncodingError),
    Invalid(String),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::Io(e) => write!(f, "io error: {e}"),
            FormatError::Json(e) => write!(f, "json error: {e}"),
            FormatError::Png(e) => write!(f, "png decode error: {e}"),
            FormatError::PngEncode(e) => write!(f, "png encode error: {e}"),
            FormatError::Invalid(msg) => write!(f, "invalid format: {msg}"),
        }
    }
}

impl std::error::Error for FormatError {}

impl From<std::io::Error> for FormatError {
    fn from(e: std::io::Error) -> Self {
        FormatError::Io(e)
    }
}
impl From<serde_json::Error> for FormatError {
    fn from(e: serde_json::Error) -> Self {
        FormatError::Json(e)
    }
}
impl From<png::DecodingError> for FormatError {
    fn from(e: png::DecodingError) -> Self {
        FormatError::Png(e)
    }
}
impl From<png::EncodingError> for FormatError {
    fn from(e: png::EncodingError) -> Self {
        FormatError::PngEncode(e)
    }
}

/// Decode the compact `HOK1` mesh binary used by the Android viewer.
#[derive(Clone, Debug)]
pub struct Hok1Meta {
    pub vertex_count: u32,
    pub index_count: u32,
}

pub fn parse_hok1(name: &str, bytes: &[u8]) -> Result<MeshData, FormatError> {
    if bytes.len() < 12 || &bytes[0..4] != b"HOK1" {
        return Err(FormatError::Invalid("missing HOK1 magic".into()));
    }
    let vertex_count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let index_count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let need = 12usize
        .checked_add(
            vertex_count
                .checked_mul(32)
                .ok_or_else(|| FormatError::Invalid("vertex overflow".into()))?,
        )
        .and_then(|v| v.checked_add(index_count.checked_mul(4)?))
        .ok_or_else(|| FormatError::Invalid("mesh size overflow".into()))?;
    if bytes.len() < need {
        return Err(FormatError::Invalid(format!(
            "truncated HOK1: need {need} bytes, got {}",
            bytes.len()
        )));
    }
    let mut vertices = Vec::with_capacity(vertex_count);
    let mut p = 12usize;
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for _ in 0..vertex_count {
        let f = |o: usize| f32::from_le_bytes(bytes[p + o..p + o + 4].try_into().unwrap());
        let position = Vec3::new(f(0), f(4), f(8));
        let normal = Vec3::new(f(12), f(16), f(20));
        let uv = Vec2::new(f(24), f(28));
        min = min.min(position);
        max = max.max(position);
        vertices.push(Vertex {
            position,
            normal,
            uv,
        });
        p += 32;
    }
    let mut indices = Vec::with_capacity(index_count);
    for _ in 0..index_count {
        indices.push(u32::from_le_bytes(bytes[p..p + 4].try_into().unwrap()));
        p += 4;
    }
    Ok(MeshData {
        name: name.to_string(),
        vertices,
        indices,
        bounds: Aabb { min, max },
    })
}

#[derive(Clone, Debug, Deserialize)]
struct Manifest {
    #[serde(default)]
    name: String,
    meshes: Vec<ManifestMesh>,
}

#[derive(Clone, Debug, Deserialize)]
struct ManifestMesh {
    name: String,
    file: String,
    #[serde(default)]
    texture: String,
    #[serde(default)]
    base_color: Option<[f32; 4]>,
    #[serde(default)]
    double_sided: Option<bool>,
    #[serde(default)]
    alpha_cutoff: Option<f32>,
}

/// Load an exported model directory: `manifest.json` + `meshes/*.hok` + `textures/*.png`.
pub fn load_model_dir(dir: &Path) -> Result<Model, FormatError> {
    let manifest_path = dir.join("manifest.json");
    let manifest: Manifest = serde_json::from_str(&std::fs::read_to_string(&manifest_path)?)?;
    let mut store = AssetStore::default();
    let mut tex_cache: HashMap<String, usize> = HashMap::new();
    let mut nodes = Vec::new();
    let mut bounds = Aabb::empty();

    for item in &manifest.meshes {
        let mesh_bytes = std::fs::read(dir.join(&item.file))?;
        let mesh = parse_hok1(&item.name, &mesh_bytes)?;
        bounds = bounds.union(&mesh.bounds);
        let mesh_index = store.meshes.len();
        store.meshes.push(mesh);

        let mut material = Material {
            name: item.name.clone(),
            base_color: item.base_color.unwrap_or([1.0; 4]),
            double_sided: item.double_sided.unwrap_or(true),
            alpha_cutoff: item.alpha_cutoff.unwrap_or(0.3),
            ..Material::default()
        };
        if !item.texture.is_empty() {
            let tex_index = if let Some(&idx) = tex_cache.get(&item.texture) {
                idx
            } else {
                let tex = load_png_texture(&item.texture, &dir.join(&item.texture))?;
                let idx = store.textures.len();
                store.textures.push(tex);
                tex_cache.insert(item.texture.clone(), idx);
                idx
            };
            material.base_color_texture = Some(tex_index);
        }
        let mat_index = store.materials.len();
        store.materials.push(material);

        let mut node = Node::default();
        node.name = item.name.clone();
        node.transform = Transform::default();
        node.mesh = Some(mesh_index);
        node.material = Some(mat_index);
        node.visible = true;
        nodes.push(node);
    }

    Ok(Model {
        name: manifest.name,
        assets: store,
        nodes,
        bounds,
    })
}

pub fn load_png_texture(name: &str, path: &Path) -> Result<Texture, FormatError> {
    let file = File::open(path)?;
    let decoder = png::Decoder::new(BufReader::new(file));
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(FormatError::Invalid(format!(
            "unsupported PNG bit depth for {name}: {:?}",
            info.bit_depth
        )));
    }
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for px in raw.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for px in raw.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        other => {
            return Err(FormatError::Invalid(format!(
                "unsupported PNG color type for {name}: {other:?}"
            )))
        }
    };
    Ok(Texture::new(name, info.width, info.height, rgba))
}

/// Minimal PNG writer used by CLI/tests (RGBA8).
pub fn write_png_rgba(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), FormatError> {
    if rgba.len() != (width * height * 4) as usize {
        return Err(FormatError::Invalid("rgba buffer size mismatch".into()));
    }
    let file = File::create(path)?;
    let w = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    Ok(())
}

/// Write a `HOK1` mesh binary (useful for asset converters/tests).
pub fn write_hok1(mesh: &MeshData) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + mesh.vertices.len() * 32 + mesh.indices.len() * 4);
    out.extend_from_slice(b"HOK1");
    out.extend_from_slice(&(mesh.vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(mesh.indices.len() as u32).to_le_bytes());
    for v in &mesh.vertices {
        for f in [
            v.position.x,
            v.position.y,
            v.position.z,
            v.normal.x,
            v.normal.y,
            v.normal.z,
            v.uv.x,
            v.uv.y,
        ] {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    for &i in &mesh.indices {
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use hok_core::Vec2;

    #[test]
    fn hok1_roundtrip() {
        let mesh = MeshData {
            name: "tri".into(),
            vertices: vec![
                Vertex {
                    position: Vec3::new(-1.0, 0.0, 0.0),
                    normal: Vec3::Z,
                    uv: Vec2::ZERO,
                },
                Vertex {
                    position: Vec3::new(1.0, 0.0, 0.0),
                    normal: Vec3::Z,
                    uv: Vec2::new(1.0, 0.0),
                },
                Vertex {
                    position: Vec3::new(0.0, 1.0, 0.0),
                    normal: Vec3::Z,
                    uv: Vec2::new(0.0, 1.0),
                },
            ],
            indices: vec![0, 1, 2],
            bounds: Aabb::from_points([
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
            ]),
        };
        let bytes = write_hok1(&mesh);
        let parsed = parse_hok1("tri", &bytes).unwrap();
        assert_eq!(parsed.vertices.len(), 3);
        assert_eq!(parsed.indices, vec![0, 1, 2]);
        assert!((parsed.vertices[1].position.x - 1.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_truncated() {
        assert!(parse_hok1("bad", b"HOK1\x01").is_err());
        assert!(parse_hok1("bad", b"NOPE\x00\x00\x00\x00\x00\x00\x00\x00").is_err());
    }
}
