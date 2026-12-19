//! Core asset types shared by all HOK renderer backends.

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::Texture;

#[derive(Clone, Debug, Default)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
}

/// Axis-aligned bounding box.
#[derive(Clone, Debug, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for Aabb {
    fn default() -> Self {
        Self::empty()
    }
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Self {
        let mut b = Self::empty();
        for p in points {
            b.expand(p);
        }
        b
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }

    pub fn expand(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        (self.max - self.min).max(Vec3::ZERO)
    }
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub bounds: Aabb,
}

impl MeshData {
    pub fn recompute_bounds(&mut self) {
        self.bounds = Aabb::from_points(self.vertices.iter().map(|v| v.position));
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// A material in the universal HOK schema. Backends map this to their own PBR
/// / GLES / WGSL material implementation.
#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    /// Index into [`AssetStore::textures`].
    pub base_color_texture: Option<usize>,
    pub normal_texture: Option<usize>,
    pub mask_texture: Option<usize>,
    pub emission_texture: Option<usize>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color_texture: None,
            normal_texture: None,
            mask_texture: None,
            emission_texture: None,
            base_color: [1.0; 4],
            metallic: 0.0,
            roughness: 0.6,
            alpha_cutoff: 0.3,
            double_sided: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AssetStore {
    pub meshes: Vec<MeshData>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
}

/// A loaded model: asset tables plus the default node placement.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub name: String,
    pub assets: AssetStore,
    /// Default scene nodes referencing meshes/materials.
    pub nodes: Vec<crate::Node>,
    pub bounds: Aabb,
}

/// Simple transform used by scene nodes.
#[derive(Clone, Debug)]
pub struct NodeTransform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for NodeTransform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl NodeTransform {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// Helper: parse a packed RGBA color.
pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Vec4 {
    Vec4::new(r, g, b, a)
}

/// Placeholder for serde-serializable material config files.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaterialConfig {
    pub name: String,
    #[serde(default = "default_color")]
    pub base_color: [f32; 4],
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_alpha_cutoff")]
    pub alpha_cutoff: f32,
    #[serde(default = "default_true")]
    pub double_sided: bool,
}

fn default_color() -> [f32; 4] {
    [1.0; 4]
}
fn default_roughness() -> f32 {
    0.6
}
fn default_alpha_cutoff() -> f32 {
    0.3
}
fn default_true() -> bool {
    true
}
