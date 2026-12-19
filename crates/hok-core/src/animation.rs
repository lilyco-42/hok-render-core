//! Skeleton / skinning / animation data model (foundation for GPU skinning).

use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub local_translation: Vec3,
    pub local_rotation: Quat,
    pub local_scale: Vec3,
}

impl Default for Bone {
    fn default() -> Self {
        Self {
            name: String::new(),
            parent: None,
            local_translation: Vec3::ZERO,
            local_rotation: Quat::IDENTITY,
            local_scale: Vec3::ONE,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
    /// Inverse bind matrices in mesh space (one per bone).
    pub inverse_bind_matrices: Vec<Mat4>,
}

impl Skeleton {
    /// Compute local matrices for the rest pose.
    pub fn local_matrices(&self) -> Vec<Mat4> {
        self.bones
            .iter()
            .map(|b| {
                Mat4::from_scale_rotation_translation(
                    b.local_scale,
                    b.local_rotation,
                    b.local_translation,
                )
            })
            .collect()
    }
}

/// Per-vertex 4-bone skin influence.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkinWeights {
    pub bone_indices: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct Keyframe<T> {
    pub time: f32,
    pub value: T,
}

#[derive(Clone, Debug)]
pub enum Track {
    Translation {
        bone: usize,
        keys: Vec<Keyframe<Vec3>>,
    },
    Rotation {
        bone: usize,
        keys: Vec<Keyframe<Quat>>,
    },
    Scale {
        bone: usize,
        keys: Vec<Keyframe<Vec3>>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<Track>,
}
