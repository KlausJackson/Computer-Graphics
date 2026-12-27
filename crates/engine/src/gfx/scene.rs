//! What to draw this frame: plain data filled in by the game and consumed by the renderer.

use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

use super::mesh::MeshId;

/// Spot lights beyond these are dropped, so add the most important ones first.
pub const MAX_SPOTS: usize = 8;
pub const MAX_GLOWS: usize = 24;

/// Procedural texture applied by the surface shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Surface {
    Smooth = 0,
    Plaster = 1,
    Wood = 2,
    Fur = 3,
    Paper = 4,
    Metal = 5,
    Tiles = 6,
    Cardboard = 7,
}

#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub color: Vec3,
    pub emission: f32,
    pub roughness: f32,
    pub metallic: f32,
    /// How much light passes through to the other side (paper, lamp shades).
    pub translucency: f32,
    pub surface: Surface,
}

impl Material {
    pub const fn new(color: Vec3) -> Self {
        Self {
            color,
            emission: 0.0,
            roughness: 0.7,
            metallic: 0.0,
            translucency: 0.0,
            surface: Surface::Smooth,
        }
    }

    pub const fn textured(color: Vec3, surface: Surface) -> Self {
        let mut material = Self::new(color);
        material.surface = surface;
        material
    }

    pub const fn metal(color: Vec3) -> Self {
        let mut material = Self::textured(color, Surface::Metal);
        material.metallic = 0.85;
        material.roughness = 0.38;
        material
    }

    pub const fn glow(mut self, emission: f32) -> Self {
        self.emission = emission;
        self
    }

    pub const fn rough(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
        self
    }

    pub const fn translucent(mut self, translucency: f32) -> Self {
        self.translucency = translucency;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub fov_degrees: f32,
}

impl Camera {
    pub const NEAR: f32 = 0.08;
    pub const FAR: f32 = 250.0;

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(self.fov_degrees.to_radians(), aspect, Self::NEAR, Self::FAR)
            * Mat4::look_to_rh(self.position, self.forward, self.up)
    }
}

/// Shadow-casting cone of light.
#[derive(Clone, Copy, Debug)]
pub struct SpotLight {
    pub position: Vec3,
    pub direction: Vec3,
    /// Linear colour multiplied by intensity.
    pub color: Vec3,
    pub range: f32,
    /// Half angles between which the cone fades out.
    pub inner_degrees: f32,
    pub outer_degrees: f32,
    /// Size of the light source: larger gives softer shadows.
    pub radius: f32,
    /// Visibility of the beam in the air.
    pub haze: f32,
}

impl SpotLight {
    pub(super) const NEAR: f32 = 0.2;

    pub(super) fn view_projection(&self) -> Mat4 {
        let direction = self.direction.normalize_or(Vec3::NEG_Y);
        let fov = (self.outer_degrees * 2.0 + 1.0).to_radians();
        Mat4::perspective_rh_gl(fov, 1.0, Self::NEAR, self.range)
            * Mat4::look_to_rh(self.position, direction, direction.any_orthonormal_vector())
    }
}

/// Small light without shadows.
#[derive(Clone, Copy, Debug)]
pub struct GlowLight {
    pub position: Vec3,
    pub color: Vec3,
    pub range: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Lit and casting shadows.
    Solid,
    /// Lit, but casting none.
    Unshadowed,
    /// Emission is added to whatever is behind; must be drawn last.
    Additive,
}

/// Meshes every game can use.
#[derive(Clone, Copy)]
pub struct Primitives {
    /// Side 1, centred.
    pub cube: MeshId,
    /// Radius 1, centred.
    pub sphere: MeshId,
    /// Radius 1, from y = 0 to y = 1.
    pub cylinder: MeshId,
    /// Radius 1 at y = 0, a point at y = 1.
    pub cone: MeshId,
    /// Radius 1 in the XY plane.
    pub ring: MeshId,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Instance {
    model: Mat4,
    color_emission: Vec4,
    /// Roughness, metallic, translucency, surface.
    parameters: Vec4,
}

pub struct Scene {
    pub primitives: Primitives,
    pub camera: Camera,
    pub spots: Vec<SpotLight>,
    pub glows: Vec<GlowLight>,
    pub ambient_sky: Vec3,
    pub ambient_ground: Vec3,
    pub(super) batches: BTreeMap<(Layer, MeshId), Vec<Instance>>,
}

impl Scene {
    pub(crate) fn new(primitives: Primitives) -> Self {
        Self {
            primitives,
            camera: Camera { position: Vec3::ZERO, forward: Vec3::NEG_Z, up: Vec3::Y, fov_degrees: 60.0 },
            spots: Vec::new(),
            glows: Vec::new(),
            ambient_sky: Vec3::splat(0.03),
            ambient_ground: Vec3::splat(0.02),
            batches: BTreeMap::new(),
        }
    }

    pub fn draw(&mut self, mesh: MeshId, transform: Mat4, material: Material) {
        self.draw_in(Layer::Solid, mesh, transform, material);
    }

    pub fn draw_in(&mut self, layer: Layer, mesh: MeshId, transform: Mat4, material: Material) {
        let Material { roughness, metallic, translucency, surface, .. } = material;
        self.batches.entry((layer, mesh)).or_default().push(Instance {
            model: transform,
            color_emission: material.color.extend(material.emission),
            parameters: Vec4::new(roughness, metallic, translucency, surface as u32 as f32),
        });
    }
}
