//! Collision world described by signed distance functions.
//!
//! A distance field answers every spatial question the games ask: how far is the
//! nearest surface, which way is "up" from it, and does a ray reach its target.
//! The smoothed variant rounds off corners, which is what lets the spider walk
//! from the floor onto a wall without any special cases.

use glam::{Quat, Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Box {
        center: Vec3,
        half: Vec3,
        rotation: Quat,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f32,
    },
    /// Upright cylinder with flat caps.
    Cylinder {
        center: Vec3,
        half_height: f32,
        radius: f32,
    },
}

impl Shape {
    pub fn distance(&self, p: Vec3) -> f32 {
        match *self {
            Shape::Box { center, half, rotation } => {
                let q = (rotation.inverse() * (p - center)).abs() - half;
                q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
            }
            Shape::Capsule { a, b, radius } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                p.distance(a + ab * t) - radius
            }
            Shape::Cylinder { center, half_height, radius } => {
                let d = p - center;
                let q = Vec2::new(Vec2::new(d.x, d.z).length() - radius, d.y.abs() - half_height);
                q.max(Vec2::ZERO).length() + q.max_element().min(0.0)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

/// The inside of a box-shaped room plus the solid shapes placed in it.
#[derive(Clone, Debug)]
pub struct World {
    pub min: Vec3,
    pub max: Vec3,
    shapes: Vec<Shape>,
}

impl World {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max, shapes: Vec::new() }
    }

    pub fn add(&mut self, shape: Shape) {
        self.shapes.push(shape);
    }

    /// Distance to the nearest surface; negative inside solids.
    pub fn distance(&self, p: Vec3) -> f32 {
        let walls = (p - self.min).min_element().min((self.max - p).min_element());
        self.shapes.iter().fold(walls, |d, shape| d.min(shape.distance(p)))
    }

    /// Like [`Self::distance`], but inner corners are rounded with radius ~`k`.
    pub fn smooth_distance(&self, p: Vec3, k: f32) -> f32 {
        let (low, high) = (p - self.min, self.max - p);
        let walls = [low.x, low.y, low.z, high.x, high.y, high.z];
        let shapes = self.shapes.iter().map(|shape| shape.distance(p));
        walls.into_iter().chain(shapes).fold(f32::INFINITY, |a, b| {
            let h = (k - (a - b).abs()).max(0.0) / k;
            a.min(b) - h * h * k * 0.25
        })
    }

    pub fn normal(&self, p: Vec3) -> Vec3 {
        gradient(p, 0.01, |q| self.distance(q))
    }

    pub fn smooth_normal(&self, p: Vec3, k: f32) -> Vec3 {
        gradient(p, 0.05, |q| self.smooth_distance(q, k))
    }

    /// Sphere-traces from `origin` along the unit vector `direction`.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<Hit> {
        const SURFACE: f32 = 0.01;
        let mut travelled = 0.0;
        for _ in 0..160 {
            let point = origin + direction * travelled;
            let gap = self.distance(point);
            if gap < SURFACE {
                return Some(Hit { point, normal: self.normal(point), distance: travelled });
            }
            travelled += gap;
            if travelled > max_distance {
                return None;
            }
        }
        None
    }

    pub fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let offset = b - a;
        let distance = offset.length();
        distance < 1e-3 || self.raycast(a, offset / distance, distance - 0.05).is_none()
    }

    /// Slides `p` along the distance gradient onto the nearest surface.
    pub fn project_to_surface(&self, mut p: Vec3) -> Vec3 {
        for _ in 0..6 {
            let gap = self.distance(p);
            if gap.abs() < 0.005 {
                break;
            }
            p -= self.normal(p) * gap;
        }
        p
    }
}

fn gradient(p: Vec3, step: f32, f: impl Fn(Vec3) -> f32) -> Vec3 {
    let axis = |a: Vec3| f(p + a * step) - f(p - a * step);
    Vec3::new(axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z)).normalize_or(Vec3::Y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room_with_crate() -> World {
        let mut world = World::new(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        world.add(Shape::Box { center: Vec3::new(0.0, 1.0, 0.0), half: Vec3::ONE, rotation: Quat::IDENTITY });
        world
    }

    #[test]
    fn distance_sees_walls_and_shapes() {
        let world = room_with_crate();
        assert!((world.distance(Vec3::new(0.0, 5.0, 0.0)) - 3.0).abs() < 1e-4);
        assert!((world.distance(Vec3::new(9.5, 5.0, 0.0)) - 0.5).abs() < 1e-4);
        assert!(world.distance(Vec3::new(0.0, 1.0, 0.0)) < 0.0);
    }

    #[test]
    fn rays_stop_at_solids() {
        let world = room_with_crate();
        let hit = world.raycast(Vec3::new(-5.0, 1.0, 0.0), Vec3::X, 50.0).unwrap();
        assert!((hit.distance - 4.0).abs() < 0.05);
        assert!(hit.normal.distance(Vec3::NEG_X) < 1e-2);
        assert!(!world.line_of_sight(Vec3::new(-5.0, 1.0, 0.0), Vec3::new(5.0, 1.0, 0.0)));
        assert!(world.line_of_sight(Vec3::new(-5.0, 3.0, 0.0), Vec3::new(5.0, 3.0, 0.0)));
    }

    #[test]
    fn projection_lands_on_surface() {
        let world = room_with_crate();
        let p = world.project_to_surface(Vec3::new(1.4, 1.2, 0.3));
        assert!(world.distance(p).abs() < 0.01);
    }
}
