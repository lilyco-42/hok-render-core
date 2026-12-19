//! Reference CPU rasterizer implementing [`hok_core::Renderer`].
//!
//! Deliberately CPU-only so the core can be rendered and snapshot-tested in CI
//! without a GPU. Mobile/Web backends (GLES/WASM) share the same model types.

use glam::{Vec3, Vec4};
use hok_core::{Frame, Model, RenderError, RenderSettings, Renderer, Scene};

pub struct CpuRenderer {
    pub width: u32,
    pub height: u32,
}

impl CpuRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl Renderer for CpuRenderer {
    fn render(
        &mut self,
        model: &Model,
        scene: &Scene,
        settings: &RenderSettings,
    ) -> Result<Frame, RenderError> {
        let width = settings.width.max(1).max(self.width);
        let height = settings.height.max(1).max(self.height);
        // Use explicit settings size; renderer's own size is a fallback default.
        let (w, h) = (settings.width.max(1), settings.height.max(1));
        let _ = (width, height);
        let mut color = vec![0.0f32; (w * h * 4) as usize];
        for y in 0..h {
            let t = y as f32 / h.max(1) as f32;
            let mut c = settings.clear_color;
            if settings.background_gradient {
                c[0] = c[0] * (1.0 - 0.15 * t);
                c[1] = c[1] * (1.0 - 0.15 * t);
                c[2] = c[2] * (1.0 + 0.35 * t);
            }
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                color[i] = c[0];
                color[i + 1] = c[1];
                color[i + 2] = c[2];
                color[i + 3] = 1.0;
            }
        }
        let mut depth = vec![f32::INFINITY; (w * h) as usize];
        let vp = scene.camera.view_projection();
        let cam_pos = scene.camera.position;
        let primary = scene.lights.first().cloned().unwrap_or_default();
        let key_dir = primary.direction.normalize_or_zero();
        let key_color = primary.color * primary.intensity;
        let fill_dir = Vec3::new(-0.5, 0.2, 0.6).normalize();

        for node in &scene.nodes {
            if !node.visible {
                continue;
            }
            let Some(mesh_idx) = node.mesh else { continue };
            let Some(mesh) = model.assets.meshes.get(mesh_idx) else {
                continue;
            };
            let material = node
                .material
                .and_then(|mi| model.assets.materials.get(mi))
                .cloned()
                .unwrap_or_default();
            let texture = material
                .base_color_texture
                .and_then(|ti| model.assets.textures.get(ti));
            let model_m = node.transform.matrix();
            let mvp = vp * model_m;

            for tri in mesh.indices.chunks_exact(3) {
                let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                let (Some(va), Some(vb), Some(vc)) = (
                    mesh.vertices.get(ia),
                    mesh.vertices.get(ib),
                    mesh.vertices.get(ic),
                ) else {
                    continue;
                };
                let clip_a = mvp * va.position.extend(1.0);
                let clip_b = mvp * vb.position.extend(1.0);
                let clip_c = mvp * vc.position.extend(1.0);
                if clip_a.w <= 1e-5 || clip_b.w <= 1e-5 || clip_c.w <= 1e-5 {
                    continue;
                }
                let to_screen = |c: Vec4| {
                    let ndc = c.truncate() / c.w;
                    (
                        (ndc.x * 0.5 + 0.5) * w as f32,
                        (1.0 - (ndc.y * 0.5 + 0.5)) * h as f32,
                        ndc.z,
                    )
                };
                let (ax, ay, az) = to_screen(clip_a);
                let (bx, by, bz) = to_screen(clip_b);
                let (cx, cy, cz) = to_screen(clip_c);
                let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
                if area.abs() < 1e-7 {
                    continue;
                }
                let min_x = ax.min(bx).min(cx).floor().max(0.0) as i32;
                let max_x = ax.max(bx).max(cx).ceil().min((w - 1) as f32) as i32;
                let min_y = ay.min(by).min(cy).floor().max(0.0) as i32;
                let max_y = ay.max(by).max(cy).ceil().min((h - 1) as f32) as i32;
                if min_x > max_x || min_y > max_y {
                    continue;
                }
                for py in min_y..=max_y {
                    for px in min_x..=max_x {
                        let fx = px as f32 + 0.5;
                        let fy = py as f32 + 0.5;
                        let w0 = ((bx - fx) * (cy - fy) - (by - fy) * (cx - fx)) / area;
                        let w1 = ((cx - fx) * (ay - fy) - (cy - fy) * (ax - fx)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                            continue;
                        }
                        let z = w0 * az + w1 * bz + w2 * cz;
                        let pi = (py as u32 * w + px as u32) as usize;
                        if z >= depth[pi] {
                            continue;
                        }
                        // Interpolate attributes
                        let pos = va.position * w0 + vb.position * w1 + vc.position * w2;
                        let normal =
                            (va.normal * w0 + vb.normal * w1 + vc.normal * w2).normalize_or_zero();
                        let uv = va.uv * w0 + vb.uv * w1 + vc.uv * w2;
                        let mut base = Vec4::from_array(material.base_color);
                        if let Some(tex) = texture {
                            let t = tex.sample_bilinear(uv.x, uv.y);
                            let s = Vec4::from_array(t);
                            base =
                                Vec4::new(base.x * s.x, base.y * s.y, base.z * s.z, base.w * s.w);
                        }
                        if base.w < material.alpha_cutoff {
                            continue;
                        }
                        let world = model_m.transform_point3(pos);
                        let view_dir = (cam_pos - world).normalize_or_zero();
                        let mut n = normal;
                        if n.dot(view_dir) < 0.0 {
                            n = -n;
                        }
                        let ndl = n.dot(key_dir).max(0.0);
                        let wrap = n.dot(key_dir) * 0.5 + 0.5;
                        let fill = n.dot(fill_dir).max(0.0) * 0.25;
                        let mut c = Vec3::new(base.x, base.y, base.z)
                            * (settings.ambient
                                + key_color * ndl * 1.05
                                + Vec3::splat(wrap * 0.12)
                                + Vec3::splat(fill));
                        let hvec = (key_dir + view_dir).normalize_or_zero();
                        let spec = n.dot(hvec).max(0.0).powf(48.0) * settings.specular_strength;
                        c += Vec3::new(1.0, 0.96, 0.88) * spec;
                        let rim =
                            (1.0 - n.dot(view_dir).max(0.0)).powf(2.5) * settings.rim_strength;
                        c += Vec3::new(0.32, 0.45, 0.75) * rim;
                        depth[pi] = z;
                        let ci = pi * 4;
                        color[ci] = c.x.clamp(0.0, 1.0);
                        color[ci + 1] = c.y.clamp(0.0, 1.0);
                        color[ci + 2] = c.z.clamp(0.0, 1.0);
                        color[ci + 3] = 1.0;
                    }
                }
            }
        }
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for c in color {
            rgba.push((c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
        Ok(Frame::new(w, h, rgba))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};
    use hok_core::{Aabb, AssetStore, Camera, Material, MeshData, Node, Transform, Vertex};

    #[test]
    fn renders_triangle() {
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
            bounds: Aabb {
                min: Vec3::new(-1.0, 0.0, 0.0),
                max: Vec3::new(1.0, 1.0, 0.0),
            },
        };
        let model = Model {
            name: "test".into(),
            assets: AssetStore {
                meshes: vec![mesh],
                materials: vec![Material {
                    base_color: [1.0, 0.2, 0.2, 1.0],
                    ..Material::default()
                }],
                textures: vec![],
            },
            nodes: vec![Node {
                mesh: Some(0),
                material: Some(0),
                transform: Transform::default(),
                visible: true,
                ..Node::default()
            }],
            bounds: Aabb {
                min: Vec3::new(-1.0, 0.0, 0.0),
                max: Vec3::new(1.0, 1.0, 0.0),
            },
        };
        let mut scene = Scene::default();
        scene.camera = Camera::default();
        scene.nodes = model.nodes.clone();
        let mut r = CpuRenderer::new(64, 64);
        let settings = RenderSettings {
            width: 64,
            height: 64,
            background_gradient: false,
            ..RenderSettings::default()
        };
        let frame = r.render(&model, &scene, &settings).unwrap();
        assert_eq!(frame.rgba.len(), 64 * 64 * 4);
        // at least some pixels must be covered by the triangle
        let bg = [frame.rgba[0], frame.rgba[1], frame.rgba[2]];
        let lit = frame
            .rgba
            .chunks_exact(4)
            .filter(|px| [px[0], px[1], px[2]] != bg)
            .count();
        assert!(lit > 50, "expected triangle pixels, got {lit}");
    }
}
