//! Short-lived glowing or solid specks: sparks, dust, paper scraps.

use glam::{Mat4, Quat, Vec3};

use crate::{
    gfx::{Layer, Material, Scene},
    math::random_unit_vector,
};

struct Particle {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    lifetime: f32,
    style: Style,
    spin: Vec3,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub material: Material,
    pub size: Vec3,
    pub gravity: f32,
    pub drag: f32,
    pub lifetime: f32,
}

impl Style {
    pub fn spark(color: Vec3) -> Self {
        Self {
            material: Material::new(color).glow(6.0),
            size: Vec3::splat(0.07),
            gravity: 9.0,
            drag: 1.0,
            lifetime: 0.7,
        }
    }
}

#[derive(Default)]
pub struct Particles {
    items: Vec<Particle>,
    rng: fastrand::Rng,
}

impl Particles {
    const MAX: usize = 1500;

    pub fn emit(&mut self, position: Vec3, velocity: Vec3, style: Style) {
        if self.items.len() >= Self::MAX {
            return;
        }
        let lifetime = style.lifetime * (0.6 + 0.8 * self.rng.f32());
        let spin = random_unit_vector(&mut self.rng) * 8.0;
        self.items.push(Particle { position, velocity, age: 0.0, lifetime, style, spin });
    }

    /// Throws `count` particles in random directions.
    pub fn burst(&mut self, position: Vec3, count: usize, speed: f32, style: Style) {
        for _ in 0..count {
            let speed = speed * (0.3 + 0.7 * self.rng.f32());
            let velocity = random_unit_vector(&mut self.rng) * speed;
            self.emit(position, velocity, style);
        }
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.items {
            p.age += dt;
            p.velocity += (Vec3::NEG_Y * p.style.gravity - p.velocity * p.style.drag) * dt;
            p.position += p.velocity * dt;
        }
        self.items.retain(|p| p.age < p.lifetime);
    }

    pub fn draw(&self, scene: &mut Scene) {
        let cube = scene.primitives.cube;
        for p in &self.items {
            let size = p.style.size * (1.0 - p.age / p.lifetime);
            let rotation = Quat::from_scaled_axis(p.spin * p.age);
            let transform = Mat4::from_scale_rotation_translation(size, rotation, p.position);
            scene.draw_in(Layer::Unshadowed, cube, transform, p.style.material);
        }
    }
}
