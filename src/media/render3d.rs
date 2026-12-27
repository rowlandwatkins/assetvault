//! Software 3D renderer for STL/OBJ files.
//!
//! Rasterizes triangles with Lambert + Blinn-Phong shading into an
//! RGBA buffer. No GPU API needed — works everywhere.
//!
//! For models up to ~50k triangles, this runs at 30+ fps at 512x512.
//! Larger models should be decimated or rendered at lower resolution.

use crate::media::mesh::{Mesh, Vec3};
use std::f32::consts::PI;

/// Camera state for orbiting around the model.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    /// Yaw (rotation around Y axis), radians.
    pub yaw: f32,
    /// Pitch (rotation around X axis), radians.
    pub pitch: f32,
    /// Zoom distance from model center.
    pub distance: f32,
    /// Pan offset.
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: PI / 4.0,
            pitch: PI / 6.0,
            distance: 3.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

/// A rendered frame: RGBA pixels.
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// RGBA pixels (width * height * 4 bytes).
    pub pixels: Vec<u8>,
}

/// The 3D renderer. Holds the mesh and camera state.
#[derive(Debug)]
pub struct Renderer {
    mesh: Option<Mesh>,
    camera: Camera,
    model_center: Vec3,
    model_radius: f32,
    width: u32,
    height: u32,
}

impl Renderer {
    /// Create a new renderer at the given resolution.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            mesh: None,
            camera: Camera::default(),
            model_center: Vec3::new(0.0, 0.0, 0.0),
            model_radius: 1.0,
            width,
            height,
        }
    }

    /// Load a mesh.
    pub fn load_mesh(&mut self, mesh: Mesh) {
        if let Some((min, max)) = mesh.bounds() {
            self.model_center = Vec3::new(
                (min.x + max.x) / 2.0,
                (min.y + max.y) / 2.0,
                (min.z + max.z) / 2.0,
            );
            let size = Vec3::new(
                (max.x - min.x).abs(),
                (max.y - min.y).abs(),
                (max.z - min.z).abs(),
            );
            self.model_radius = size.length() / 2.0 + 0.001;
        }
        // Renderer indexes `normals[i]` per vertex; make sure the mesh has a
        // valid per-vertex normal array before use.
        let mut mesh = mesh;
        mesh.ensure_normals();
        self.mesh = Some(mesh);
    }

    /// Set camera.
    pub fn set_camera(&mut self, camera: Camera) {
        self.camera = camera;
    }

    /// Get camera.
    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// Model center.
    #[allow(dead_code, reason = "retained for viewer framing calculations")]
    pub fn model_center(&self) -> Vec3 {
        self.model_center
    }

    /// Model radius (for zoom limits).
    pub fn model_radius(&self) -> f32 {
        self.model_radius
    }

    /// Render one frame.
    pub fn render(&self) -> Option<Frame> {
        let mesh = self.mesh.as_ref()?;
        let normals = mesh.normals.as_ref()?;

        let w = self.width as i32;
        let h = self.height as i32;
        let wp = self.width as usize;
        let hp = self.height as usize;

        // Clear framebuffer (dark background)
        let mut color_buf = vec![0u32; wp * hp]; // packed RGBA
        let mut depth_buf = vec![f32::MAX; wp * hp];

        // Build view matrix
        let view = self.build_view();

        // Build projection matrix
        let proj = self.build_projection();

        // Light direction (world space, pointing towards light)
        let light_dir = Vec3::new(0.5, 0.8, 0.6).normalized();

        // Camera position (for specular)
        let cam_pos = self.camera_position();

        // Transform vertices to clip space
        let mut clip: Vec<[f32; 4]> = Vec::with_capacity(mesh.positions.len());
        let mut world: Vec<Vec3> = Vec::with_capacity(mesh.positions.len());
        let mut world_normals: Vec<Vec3> = Vec::with_capacity(mesh.positions.len());

        for i in 0..mesh.positions.len() {
            let p = mesh.positions[i];
            let n = normals[i];

            // World space = model space (no model transform)
            world.push(p);

            // Transform normal by view rotation
            let wn = self.transform_normal(view, n);
            world_normals.push(wn);

            // Transform to clip space
            let c = self.transform_point(proj, view, p);
            clip.push(c);
        }

        // Rasterize triangles
        for tri in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];

            let ca = clip[a];
            let cb = clip[b];
            let cc = clip[c];

            // Near plane clip (simple: reject if any vertex behind near plane)
            if ca[3] <= 0.0 || cb[3] <= 0.0 || cc[3] <= 0.0 {
                continue;
            }

            // Perspective divide
            let pa = [ca[0] / ca[3], ca[1] / ca[3]];
            let pb = [cb[0] / cb[3], cb[1] / cb[3]];
            let pc = [cc[0] / cc[3], cc[1] / cc[3]];

            // NDC to screen
            let sa = ndc_to_screen(pa[0], pa[1], w, h);
            let sb = ndc_to_screen(pb[0], pb[1], w, h);
            let sc = ndc_to_screen(pc[0], pc[1], w, h);

            // Bounding box
            let min_x = sa.0.min(sb.0).min(sc.0).max(0.0) as i32;
            let max_x = sa.0.max(sb.0).max(sc.0).min((w - 1) as f32) as i32;
            let min_y = sa.1.min(sb.1).min(sc.1).max(0.0) as i32;
            let max_y = sa.1.max(sb.1).max(sc.1).min((h - 1) as f32) as i32;

            if min_x > max_x || min_y > max_y {
                continue;
            }

            // Edge functions
            let area = edge_func([sa.0, sa.1], [sb.0, sb.1], [sc.0, sc.1]);
            if area.abs() < 1e-8 {
                continue;
            }

            // Cull back faces (in screen space, Y is flipped)
            if area > 0.0 {
                continue;
            }

            // Lighting (computed once per triangle - flat shading)
            let normal = world_normals[a];
            let view_dir = (cam_pos - world[a]).normalized();
            let diff = (normal.dot(light_dir)).max(0.0);
            let half_dir = (light_dir + view_dir).normalized();
            let spec = (normal.dot(half_dir)).max(0.0).powi(32) * 0.3;

            let albedo_r = 0.75f32;
            let albedo_g = 0.78f32;
            let albedo_b = 0.82f32;
            let ambient_r = 0.25f32;
            let ambient_g = 0.25f32;
            let ambient_b = 0.28f32;
            let light_r = 1.0f32;
            let light_g = 0.95f32;
            let light_b = 0.9f32;

            let r = (albedo_r * (ambient_r + light_r * diff) + spec).clamp(0.0, 1.0);
            let g = (albedo_g * (ambient_g + light_g * diff) + spec).clamp(0.0, 1.0);
            let b = (albedo_b * (ambient_b + light_b * diff) + spec).clamp(0.0, 1.0);

            let color = pack_rgba(r, g, b, 1.0);

            // Depth interpolation (1/z for perspective-correct)
            let inv_za = 1.0 / ca[3];
            let inv_zb = 1.0 / cb[3];
            let inv_zc = 1.0 / cc[3];

            let inv_area = 1.0 / area;

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let p = [px as f32 + 0.5, py as f32 + 0.5];

                    let w0 = edge_func([sb.0, sb.1], [sc.0, sc.1], p) * inv_area;
                    let w1 = edge_func([sc.0, sc.1], [sa.0, sa.1], p) * inv_area;
                    let w2 = edge_func([sa.0, sa.1], [sb.0, sb.1], p) * inv_area;

                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }

                    // Perspective-correct depth
                    let inv_z = w0 * inv_za + w1 * inv_zb + w2 * inv_zc;
                    let z = if inv_z > 1e-8 { 1.0 / inv_z } else { f32::MAX };

                    let idx = (py * w + px) as usize;
                    if z < depth_buf[idx] {
                        depth_buf[idx] = z;
                        color_buf[idx] = color;
                    }
                }
            }
        }

        // Convert packed RGBA to byte buffer
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for &c in &color_buf {
            pixels.extend_from_slice(&c.to_le_bytes());
        }

        Some(Frame {
            width: self.width,
            height: self.height,
            pixels,
        })
    }

    /// Build the view matrix from camera state.
    fn build_view(&self) -> [f32; 16] {
        let cp = self.camera.pitch;
        let cy = self.camera.yaw;
        let d = self.camera.distance;

        let eye = [
            self.model_center.x + d * cp.cos() * cy.sin() + self.camera.pan_x,
            self.model_center.y + d * cp.sin() + self.camera.pan_y,
            self.model_center.z + d * cp.cos() * cy.cos(),
        ];
        let center = [
            self.model_center.x + self.camera.pan_x,
            self.model_center.y + self.camera.pan_y,
            self.model_center.z,
        ];
        look_at(&eye, &center, &[0.0, 1.0, 0.0])
    }

    /// Build the projection matrix.
    fn build_projection(&self) -> [f32; 16] {
        let aspect = self.width as f32 / self.height.max(1) as f32;
        perspective(PI / 4.0, aspect, 0.1, 100.0)
    }

    /// Camera position in world space.
    fn camera_position(&self) -> Vec3 {
        let cp = self.camera.pitch;
        let cy = self.camera.yaw;
        let d = self.camera.distance;
        Vec3::new(
            self.model_center.x + d * cp.cos() * cy.sin() + self.camera.pan_x,
            self.model_center.y + d * cp.sin() + self.camera.pan_y,
            self.model_center.z + d * cp.cos() * cy.cos(),
        )
    }

    /// Transform a point by proj * view.
    fn transform_point(&self, proj: [f32; 16], view: [f32; 16], p: Vec3) -> [f32; 4] {
        // view * p
        let vp = [
            view[0] * p.x + view[4] * p.y + view[8] * p.z + view[12],
            view[1] * p.x + view[5] * p.y + view[9] * p.z + view[13],
            view[2] * p.x + view[6] * p.y + view[10] * p.z + view[14],
            view[3] * p.x + view[7] * p.y + view[11] * p.z + view[15],
        ];
        // proj * vp
        [
            proj[0] * vp[0] + proj[4] * vp[1] + proj[8] * vp[2] + proj[12] * vp[3],
            proj[1] * vp[0] + proj[5] * vp[1] + proj[9] * vp[2] + proj[13] * vp[3],
            proj[2] * vp[0] + proj[6] * vp[1] + proj[10] * vp[2] + proj[14] * vp[3],
            proj[3] * vp[0] + proj[7] * vp[1] + proj[11] * vp[2] + proj[15] * vp[3],
        ]
    }

    /// Transform a normal by the rotation part of the view matrix.
    fn transform_normal(&self, view: [f32; 16], n: Vec3) -> Vec3 {
        let x = view[0] * n.x + view[4] * n.y + view[8] * n.z;
        let y = view[1] * n.x + view[5] * n.y + view[9] * n.z;
        let z = view[2] * n.x + view[6] * n.y + view[10] * n.z;
        Vec3::new(x, y, z).normalized()
    }

    /// Resize.
    #[allow(dead_code, reason = "retained for viewport management")]
    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }
}

/// Edge function for barycentric coordinates.
fn edge_func(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
}

/// Convert NDC to screen coordinates.
fn ndc_to_screen(x: f32, y: f32, w: i32, h: i32) -> (f32, f32) {
    (
        (x * 0.5 + 0.5) * w as f32,
        (1.0 - (y * 0.5 + 0.5)) * h as f32, // flip Y
    )
}

/// Pack RGBA floats into a u32.
fn pack_rgba(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let r = (r * 255.0) as u32;
    let g = (g * 255.0) as u32;
    let b = (b * 255.0) as u32;
    let a = (a * 255.0) as u32;
    (a << 24) | (b << 16) | (g << 8) | r
}

/// Look-at matrix (column-major).
fn look_at(eye: &[f32; 3], center: &[f32; 3], up: &[f32; 3]) -> [f32; 16] {
    let f = normalize3(&[center[0] - eye[0], center[1] - eye[1], center[2] - eye[2]]);
    let s = normalize3(&[
        f[1] * up[2] - f[2] * up[1],
        f[2] * up[0] - f[0] * up[2],
        f[0] * up[1] - f[1] * up[0],
    ]);
    let u = [
        s[1] * f[2] - s[2] * f[1],
        s[2] * f[0] - s[0] * f[2],
        s[0] * f[1] - s[1] * f[0],
    ];

    [
        s[0],
        u[0],
        -f[0],
        0.0,
        s[1],
        u[1],
        -f[1],
        0.0,
        s[2],
        u[2],
        -f[2],
        0.0,
        -(s[0] * eye[0] + s[1] * eye[1] + s[2] * eye[2]),
        -(u[0] * eye[0] + u[1] * eye[1] + u[2] * eye[2]),
        f[0] * eye[0] + f[1] * eye[1] + f[2] * eye[2],
        1.0,
    ]
}

/// Perspective projection (column-major).
fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (fov_y / 2.0).tan();
    let nf = 1.0 / (near - far);

    [
        f / aspect,
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        (far + near) * nf,
        -1.0,
        0.0,
        0.0,
        2.0 * far * near * nf,
        0.0,
    ]
}

fn normalize3(v: &[f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-10);
    [v[0] / len, v[1] / len, v[2] / len]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_empty_mesh_returns_none() {
        let r = Renderer::new(128, 128);
        assert!(r.render().is_none());
    }

    #[test]
    fn render_triangle_produces_pixels() {
        // Simple triangle mesh
        let mut mesh = Mesh {
            positions: vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
            ],
            indices: vec![0, 1, 2],
            normals: None,
            format: "test".to_string(),
        };
        mesh.compute_normals();

        let mut r = Renderer::new(128, 128);
        r.load_mesh(mesh);
        r.set_camera(Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 3.0,
            pan_x: 0.0,
            pan_y: 0.0,
        });

        let frame = r.render().unwrap();
        assert_eq!(frame.width, 128);
        assert_eq!(frame.height, 128);
        assert_eq!(frame.pixels.len(), 128 * 128 * 4);

        // Some pixels should be non-background (the triangle)
        let bg = 0u32; // packed background
        let non_bg = frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| {
                let r = px[0] as u32;
                let g = px[1] as u32;
                let b = px[2] as u32;
                let a = px[3] as u32;
                (a << 24) | (b << 16) | (g << 8) | r != bg
            })
            .count();
        assert!(non_bg > 10, "expected some lit pixels, got {non_bg}");
    }

    #[test]
    fn camera_orbit_changes_view() {
        let mut mesh = Mesh {
            positions: vec![
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            indices: vec![0, 1, 3, 1, 2, 3, 0, 3, 2, 2, 3, 0],
            normals: None,
            format: "test".to_string(),
        };
        mesh.compute_normals();

        let mut r = Renderer::new(64, 64);
        r.load_mesh(mesh);

        let mut cam1 = Camera::default();
        r.set_camera(cam1);
        let f1 = r.render().unwrap();

        cam1.yaw += 1.0;
        r.set_camera(cam1);
        let f2 = r.render().unwrap();

        // Frames should differ (different viewing angle)
        assert_ne!(f1.pixels, f2.pixels);
    }

    #[test]
    fn resize_changes_frame_size() {
        let mut r = Renderer::new(100, 100);
        r.resize(200, 150);
        assert_eq!(r.width, 200);
        assert_eq!(r.height, 150);
    }
}
