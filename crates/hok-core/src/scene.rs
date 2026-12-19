//! Scene graph and render settings.

use glam::{Mat4, Quat, Vec3};

use crate::{Camera, Light};

#[derive(Clone, Debug)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub transform: Transform,
    pub mesh: Option<usize>,
    pub material: Option<usize>,
    pub visible: bool,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            name: String::new(),
            transform: Transform::default(),
            mesh: None,
            material: None,
            visible: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub camera: Camera,
    pub lights: Vec<Light>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            camera: Camera::default(),
            lights: vec![Light::default()],
        }
    }
}

#[derive(Clone, Debug)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    pub clear_color: [f32; 4],
    pub ambient: Vec3,
    pub specular_strength: f32,
    pub rim_strength: f32,
    pub wireframe: bool,
    pub background_gradient: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            width: 720,
            height: 1100,
            clear_color: [0.045, 0.05, 0.065, 1.0],
            ambient: Vec3::new(0.30, 0.34, 0.42) * 0.70,
            specular_strength: 0.30,
            rim_strength: 0.30,
            wireframe: false,
            background_gradient: true,
        }
    }
}
