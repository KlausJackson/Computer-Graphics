//! The four coloured lamps the spider feeds on.

use engine::{
    gfx::{SpotLight, MAX_SPOTS},
    glam::Vec3,
    sdf::World,
};

use crate::room::{HALF_SIZE, HEIGHT};

pub const COUNT: usize = 4;
/// How close the spider has to be to feed.
pub const FEEDING_RANGE: f32 = 3.4;
const FEEDING_SECONDS: f32 = 5.0;
/// Draining a lamp crackles: hunters this close come to look.
pub const FEEDING_NOISE: f32 = 20.0;
const RANGE: f32 = 52.0;
const INTENSITY: f32 = 2.7;

// Every lamp or bot carries one shadow-casting light.
const _: () = assert!(COUNT < MAX_SPOTS);

#[derive(Clone, Copy)]
pub struct Lamp {
    pub position: Vec3,
    pub color: Vec3,
    /// 1 when untouched, 0 when drained.
    pub energy: f32,
}

/// Same corners and colours as in the original C++ program.
pub fn all() -> [Lamp; COUNT] {
    const INSET: f32 = 1.3;
    let corner = |x: f32, z: f32, color: Vec3| Lamp {
        position: Vec3::new(x * (HALF_SIZE - INSET), HEIGHT - INSET, z * (HALF_SIZE - INSET)),
        color,
        energy: 1.0,
    };
    [
        corner(-1.0, -1.0, Vec3::new(1.0, 0.16, 0.10)),
        corner(1.0, -1.0, Vec3::new(0.85, 0.80, 0.70)),
        corner(1.0, 1.0, Vec3::new(0.14, 0.85, 0.25)),
        corner(-1.0, 1.0, Vec3::new(0.16, 0.34, 1.0)),
    ]
}

impl Lamp {
    pub fn is_lit(&self) -> bool {
        self.energy > 0.0
    }

    /// Returns true at the moment the lamp goes out.
    pub fn drain(&mut self, dt: f32) -> bool {
        let was_lit = self.is_lit();
        self.energy = (self.energy - dt / FEEDING_SECONDS).max(0.0);
        was_lit && !self.is_lit()
    }

    /// Brightness factor; flickers while half empty.
    pub fn brightness(&self, time: f32) -> f32 {
        if self.energy >= 1.0 || self.energy <= 0.0 {
            return self.energy;
        }
        let flicker = 0.75 + 0.25 * (time * 31.0).sin() * (time * 17.0).sin();
        (0.25 + 0.75 * self.energy) * flicker
    }

    pub fn light(&self, time: f32) -> SpotLight {
        let room_center = Vec3::new(0.0, HEIGHT * 0.42, 0.0);
        SpotLight {
            position: self.position,
            direction: (room_center - self.position).normalize(),
            color: self.color * INTENSITY * self.brightness(time),
            range: RANGE,
            inner_degrees: 52.0,
            outer_degrees: 66.0,
            radius: 0.35,
            haze: 0.0055,
        }
    }

    /// How strongly this lamp lights up `point`, from 0 to about 1.
    pub fn exposure_at(&self, point: Vec3, world: &World) -> f32 {
        if !self.is_lit() || !world.line_of_sight(point, self.position) {
            return 0.0;
        }
        let x = point.distance(self.position) / RANGE;
        self.energy / (1.0 + 12.0 * x * x)
    }
}
