//! Builds a room: every solid prop is added to the collision world and the scene together.

use glam::{Mat4, Quat, Vec3};

use crate::{
    gfx::{Material, Scene},
    math::segment_transform,
    sdf::{Shape, World},
};

#[derive(Clone, Copy)]
enum Primitive {
    Cube,
    Cylinder,
    Sphere,
}

#[derive(Clone, Copy)]
struct Prop {
    primitive: Primitive,
    transform: Mat4,
    material: Material,
}

pub struct Level {
    pub world: World,
    props: Vec<Prop>,
}

impl Level {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { world: World::new(min, max), props: Vec::new() }
    }

    pub fn block(&mut self, center: Vec3, size: Vec3, material: Material) {
        self.rotated_block(center, size, Quat::IDENTITY, material);
    }

    pub fn rotated_block(&mut self, center: Vec3, size: Vec3, rotation: Quat, material: Material) {
        self.world.add(Shape::Box { center, half: size * 0.5, rotation });
        self.decor_block(center, size, rotation, material);
    }

    /// Upright cylinder standing on `base`.
    pub fn cylinder(&mut self, base: Vec3, radius: f32, height: f32, material: Material) {
        let half_height = height * 0.5;
        self.world.add(Shape::Cylinder { center: base + Vec3::Y * half_height, half_height, radius });
        self.decor_rod(base, base + Vec3::Y * height, radius, material);
    }

    pub fn rod(&mut self, a: Vec3, b: Vec3, radius: f32, material: Material) {
        self.world.add(Shape::Capsule { a, b, radius });
        self.decor_rod(a, b, radius, material);
    }

    /// Visible only: no collision.
    pub fn decor_block(&mut self, center: Vec3, size: Vec3, rotation: Quat, material: Material) {
        let transform = Mat4::from_scale_rotation_translation(size, rotation, center);
        self.props.push(Prop { primitive: Primitive::Cube, transform, material });
    }

    /// Visible only: no collision.
    pub fn decor_rod(&mut self, a: Vec3, b: Vec3, radius: f32, material: Material) {
        let transform = segment_transform(a, b, radius);
        self.props.push(Prop { primitive: Primitive::Cylinder, transform, material });
    }

    /// Visible only: no collision.
    pub fn decor_sphere(&mut self, center: Vec3, radius: f32, material: Material) {
        let transform = Mat4::from_scale_rotation_translation(Vec3::splat(radius), Quat::IDENTITY, center);
        self.props.push(Prop { primitive: Primitive::Sphere, transform, material });
    }

    /// Adds visible floor, ceiling and walls around the collision bounds.
    ///
    /// The -X wall is left out when `open_left` is set, so that a room can build its own (with a window).
    pub fn shell(&mut self, floor: Material, walls: Material, ceiling: Material, open_left: bool) {
        const T: f32 = 1.0; // wall thickness
        let (min, max) = (self.world.min, self.world.max);
        let (center, size) = ((min + max) * 0.5, max - min);
        let mut slab = |offset: Vec3, size: Vec3, material: Material| {
            self.decor_block(center + offset, size, Quat::IDENTITY, material);
        };
        let reach = (size + T) * 0.5;
        slab(Vec3::NEG_Y * reach.y, Vec3::new(size.x, T, size.z), floor);
        slab(Vec3::Y * reach.y, Vec3::new(size.x, T, size.z), ceiling);
        slab(Vec3::Z * reach.z, Vec3::new(size.x + 2.0 * T, size.y, T), walls);
        slab(Vec3::NEG_Z * reach.z, Vec3::new(size.x + 2.0 * T, size.y, T), walls);
        slab(Vec3::X * reach.x, Vec3::new(T, size.y, size.z), walls);
        if !open_left {
            slab(Vec3::NEG_X * reach.x, Vec3::new(T, size.y, size.z), walls);
        }
    }

    pub fn draw(&self, scene: &mut Scene) {
        for prop in &self.props {
            let mesh = match prop.primitive {
                Primitive::Cube => scene.primitives.cube,
                Primitive::Cylinder => scene.primitives.cylinder,
                Primitive::Sphere => scene.primitives.sphere,
            };
            scene.draw(mesh, prop.transform, prop.material);
        }
    }
}
