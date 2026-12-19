//! Platform-agnostic rendering core for Honor of Kings extracted assets.
//!
//! This crate intentionally has no GPU/platform dependencies. Backends
//! (`hok-render-cpu`, future `hok-render-gles`, `hok-render-wgpu`, WASM/Android
//! bindings) implement [`Renderer`] over the shared asset and scene model.

use std::fmt;

pub use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};

pub mod animation;
pub mod asset;
pub mod camera;
pub mod scene;
pub mod texture;

pub use animation::{AnimationClip, Bone, Skeleton, SkinWeights, Track};
pub use asset::{Aabb, AssetStore, Material, MeshData, Model, Vertex};
pub use camera::{Camera, Light};
pub use scene::{Node, RenderSettings, Scene, Transform};
pub use texture::{Texture, TextureSample};

/// A rendered RGBA8 frame produced by any [`Renderer`] backend.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        debug_assert_eq!(rgba.len(), (width * height * 4) as usize);
        Self {
            width,
            height,
            rgba,
        }
    }
}

/// Backend error type.
#[derive(Debug)]
pub enum RenderError {
    InvalidScene(String),
    Backend(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::InvalidScene(msg) => write!(f, "invalid scene: {msg}"),
            RenderError::Backend(msg) => write!(f, "renderer backend error: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Implemented by every rendering backend (CPU, GLES, Vulkan, WebGPU, ...).
pub trait Renderer {
    fn render(
        &mut self,
        model: &Model,
        scene: &Scene,
        settings: &RenderSettings,
    ) -> Result<Frame, RenderError>;
}

/// Version of the core ABI/types (bumped when the public data model changes).
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
