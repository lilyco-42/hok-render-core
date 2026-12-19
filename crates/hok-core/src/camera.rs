//! Camera + light definitions.

use glam::{Mat4, Vec3};

#[derive(Clone, Debug)]
pub struct Camera {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_y_deg: f32,
    pub aspect: f32,
    pub znear: f32,
    pub zfar: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 1.0, 4.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::Y,
            fov_y_deg: 35.0,
            aspect: 9.0 / 16.0,
            znear: 0.05,
            zfar: 200.0,
        }
    }
}

impl Camera {
    /// Orbit camera around `target` (Y-up world).
    pub fn orbit(target: Vec3, distance: f32, yaw_deg: f32, pitch_deg: f32, aspect: f32) -> Self {
        let yaw = yaw_deg.to_radians();
        let pitch = pitch_deg.to_radians();
        let cp = pitch.cos();
        let offset = Vec3::new(
            distance * cp * yaw.sin(),
            distance * pitch.sin(),
            distance * cp * yaw.cos(),
        );
        let mut c = Self::default();
        c.position = target + offset;
        c.target = target;
        c.aspect = aspect.max(0.0001);
        c
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.position, self.target, self.up)
    }

    pub fn projection_matrix(&self) -> Mat4 {
        Mat4::perspective_rh(
            self.fov_y_deg.to_radians(),
            self.aspect,
            self.znear,
            self.zfar,
        )
    }

    pub fn view_projection(&self) -> Mat4 {
        self.projection_matrix() * self.view_matrix()
    }
}

#[derive(Clone, Debug)]
pub struct Light {
    /// Direction *towards* the light source (normalized).
    pub direction: Vec3,
    pub color: Vec3,
    pub intensity: f32,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            direction: Vec3::new(0.35, 0.65, 0.70).normalize(),
            color: Vec3::ONE,
            intensity: 1.0,
        }
    }
}
