//! Procedural triangle meshes.

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub color: Vec3,
}

/// Handle to a mesh stored in the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MeshId(pub(super) usize);

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Cube with side 1 around the origin.
    pub fn cube() -> Self {
        let mut mesh = Self::default();
        for normal in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            let u = normal.any_orthonormal_vector();
            let v = normal.cross(u);
            let corner = |a: f32, b: f32| (normal + u * a + v * b) * 0.5;
            let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(corners.map(|position| vertex(position, normal)));
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
        mesh
    }

    /// Sphere with radius 1 around the origin.
    pub fn sphere(rings: u32, slices: u32) -> Self {
        Self::grid(rings, slices, |v, u| {
            let (theta, phi) = (v * PI, u * TAU);
            let p = Vec3::new(theta.sin() * phi.cos(), theta.cos(), theta.sin() * phi.sin());
            (p, p)
        })
    }

    /// Capped cone frustum from y = 0 (radius `bottom`) to y = `height` (radius `top`).
    pub fn frustum(bottom: f32, top: f32, height: f32, slices: u32) -> Self {
        let slope = (bottom - top) / height;
        let mut mesh = Self::grid(1, slices, |v, u| {
            let (sin, cos) = (u * TAU).sin_cos();
            let radius = top + (bottom - top) * v;
            let position = Vec3::new(radius * cos, height * (1.0 - v), radius * sin);
            (position, Vec3::new(cos, slope, sin).normalize())
        });
        for (y, radius, normal) in [(0.0, bottom, Vec3::NEG_Y), (height, top, Vec3::Y)] {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(vertex(Vec3::Y * y, normal));
            for i in 0..slices {
                let (sin, cos) = (i as f32 / slices as f32 * TAU).sin_cos();
                mesh.vertices.push(vertex(Vec3::new(radius * cos, y, radius * sin), normal));
                mesh.indices.extend([base, base + 1 + i, base + 1 + (i + 1) % slices]);
            }
        }
        mesh
    }

    /// Ring with radius 1 in the XY plane.
    pub fn torus(tube: f32, rings: u32, slices: u32) -> Self {
        Self::grid(rings, slices, |v, u| {
            let (sin, cos) = (u * TAU).sin_cos();
            let (tube_sin, tube_cos) = (v * TAU).sin_cos();
            let normal = Vec3::new(cos * tube_cos, sin * tube_cos, tube_sin);
            (Vec3::new(cos, sin, 0.0) + normal * tube, normal)
        })
    }

    fn grid(rows: u32, columns: u32, point: impl Fn(f32, f32) -> (Vec3, Vec3)) -> Self {
        let mut mesh = Self::default();
        for row in 0..=rows {
            for column in 0..=columns {
                let (p, n) = point(row as f32 / rows as f32, column as f32 / columns as f32);
                mesh.vertices.push(vertex(p, n));
            }
        }
        let stride = columns + 1;
        for row in 0..rows {
            for column in 0..columns {
                let a = row * stride + column;
                mesh.indices.extend([a, a + 1, a + stride, a + 1, a + stride + 1, a + stride]);
            }
        }
        mesh
    }

    /// Adds one flat-shaded triangle.
    pub fn add_triangle(&mut self, corners: [Vec3; 3], color: Vec3) {
        let [a, b, c] = corners;
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
        let base = self.vertices.len() as u32;
        self.vertices.extend(corners.map(|position| Vertex { position, normal, color }));
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// Adds a thin three-sided spike that is shaded like the skin it grows from.
    pub fn add_hair(&mut self, root: Vec3, tip: Vec3, radius: f32, normal: Vec3, color: Vec3) {
        let side = (tip - root).normalize_or(Vec3::Y).any_orthonormal_vector() * radius;
        let other = (tip - root).normalize_or(Vec3::Y).cross(side);
        let base = self.vertices.len() as u32;
        let roots = [side, -side * 0.5 + other * 0.87, -side * 0.5 - other * 0.87];
        for (position, color) in roots.map(|o| (root + o, color * 0.6)).into_iter().chain([(tip, color)]) {
            self.vertices.push(Vertex { position, normal, color });
        }
        self.indices.extend([0, 1, 3, 1, 2, 3, 2, 0, 3].map(|i| base + i));
    }

    pub fn merge(&mut self, other: &MeshData) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| base + i));
    }

    pub fn transformed(mut self, transform: Mat4) -> Self {
        let normals = Mat3::from_mat4(transform).inverse().transpose();
        for v in &mut self.vertices {
            v.position = transform.transform_point3(v.position);
            v.normal = (normals * v.normal).normalize_or(Vec3::Y);
        }
        self
    }

    /// Recolours every vertex from its position.
    pub fn colored(mut self, color: impl Fn(Vec3) -> Vec3) -> Self {
        for v in &mut self.vertices {
            v.color = color(v.position);
        }
        self
    }
}

fn vertex(position: Vec3, normal: Vec3) -> Vertex {
    Vertex { position, normal, color: Vec3::ONE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_are_well_formed() {
        for mesh in [
            MeshData::cube(),
            MeshData::sphere(8, 12),
            MeshData::frustum(1.0, 0.5, 2.0, 12),
            MeshData::torus(0.1, 6, 24),
        ] {
            assert_eq!(mesh.indices.len() % 3, 0);
            assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.vertices.len()));
            assert!(mesh.vertices.iter().all(|v| (v.normal.length() - 1.0).abs() < 1e-3));
        }
    }
}
