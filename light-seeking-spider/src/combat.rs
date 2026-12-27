//! Projectiles: the hunters' bolts and the spider's webs.

use engine::{glam::Vec3, sdf::World};

#[derive(Clone, Copy)]
pub struct Bolt {
    pub position: Vec3,
    pub velocity: Vec3,
    pub damage: f32,
}

#[derive(Clone, Copy)]
pub struct Web {
    pub position: Vec3,
    pub velocity: Vec3,
}

pub const WEB_SPEED: f32 = 34.0;
const WEB_GRAVITY: f32 = 5.0;

/// Moves a projectile one step; returns the point where it hit a wall, if it did.
fn advance(position: &mut Vec3, velocity: Vec3, world: &World, dt: f32) -> Option<Vec3> {
    let hit = world.raycast(*position, velocity.normalize_or(Vec3::NEG_Y), velocity.length() * dt);
    *position += velocity * dt;
    hit.map(|hit| hit.point)
}

/// True if the segment travelled this step passes within `radius` of `target`.
fn passed_through(position: Vec3, velocity: Vec3, dt: f32, target: Vec3, radius: f32) -> bool {
    let start = position - velocity * dt;
    let step = position - start;
    let t = ((target - start).dot(step) / step.length_squared().max(1e-6)).clamp(0.0, 1.0);
    target.distance(start + step * t) < radius
}

pub enum Impact {
    None,
    Wall(Vec3),
    /// Index of the target that was hit.
    Target(usize),
}

impl Bolt {
    pub fn update(&mut self, world: &World, target: Vec3, radius: f32, dt: f32) -> Impact {
        let wall = advance(&mut self.position, self.velocity, world, dt);
        if passed_through(self.position, self.velocity, dt, target, radius) {
            return Impact::Target(0);
        }
        wall.map_or(Impact::None, Impact::Wall)
    }
}

impl Web {
    pub fn update(
        &mut self,
        world: &World,
        targets: impl IntoIterator<Item = Vec3>,
        radius: f32,
        dt: f32,
    ) -> Impact {
        self.velocity += Vec3::NEG_Y * WEB_GRAVITY * dt;
        let wall = advance(&mut self.position, self.velocity, world, dt);
        let hit = targets
            .into_iter()
            .position(|target| passed_through(self.position, self.velocity, dt, target, radius));
        match (hit, wall) {
            (Some(index), _) => Impact::Target(index),
            (None, Some(point)) => Impact::Wall(point),
            (None, None) => Impact::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_projectiles_do_not_tunnel() {
        let world = World::new(Vec3::splat(-10.0), Vec3::splat(10.0));
        let mut web = Web { position: Vec3::ZERO, velocity: Vec3::X * 100.0 };
        assert!(matches!(web.update(&world, [Vec3::X * 4.0], 0.5, 0.1), Impact::Target(0)));
        let mut web = Web { position: Vec3::ZERO, velocity: Vec3::X * 200.0 };
        assert!(matches!(web.update(&world, [], 0.5, 0.1), Impact::Wall(p) if (p.x - 10.0).abs() < 0.1));
    }
}
