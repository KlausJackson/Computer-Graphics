//! The study: a giant room when you are made of a single sheet of paper.

use std::f32::consts::TAU;

use engine::{
    gfx::{Material, SpotLight, Surface},
    glam::{Quat, Vec3},
    level::Level,
    sdf::Shape,
};

pub const HALF_SIZE: f32 = 45.0;
pub const HEIGHT: f32 = 34.0;

const FLOOR: Material = Material::textured(Vec3::new(0.34, 0.25, 0.19), Surface::Wood).rough(0.4);
const WALL: Material = Material::textured(Vec3::new(0.42, 0.43, 0.46), Surface::Plaster).rough(0.9);
const CEILING: Material = Material::textured(Vec3::new(0.38, 0.38, 0.40), Surface::Plaster).rough(0.95);
const OAK: Material = Material::textured(Vec3::new(0.46, 0.30, 0.18), Surface::Wood).rough(0.5);
const WALNUT: Material = Material::textured(Vec3::new(0.27, 0.17, 0.11), Surface::Wood).rough(0.45);
const FRAME: Material = Material::new(Vec3::new(0.55, 0.55, 0.55)).rough(0.5);
const STEEL: Material = Material::metal(Vec3::new(0.50, 0.52, 0.55));
const BRASS: Material = Material::metal(Vec3::new(0.75, 0.55, 0.26));
const CLOTH: Material = Material::textured(Vec3::new(0.30, 0.34, 0.45), Surface::Plaster).rough(1.0);
const PAGES: Material = Material::textured(Vec3::new(0.75, 0.71, 0.60), Surface::Cardboard).rough(0.9);

const BOOK_COLORS: [Vec3; 6] = [
    Vec3::new(0.42, 0.09, 0.08),
    Vec3::new(0.10, 0.22, 0.36),
    Vec3::new(0.12, 0.28, 0.17),
    Vec3::new(0.48, 0.36, 0.15),
    Vec3::new(0.26, 0.14, 0.30),
    Vec3::new(0.36, 0.34, 0.32),
];

const WINDOW_HALF_WIDTH: f32 = 13.0;
const WINDOW_BOTTOM: f32 = 9.0;
const WINDOW_TOP: f32 = 28.0;
pub const MOON: Vec3 = Vec3::new(-105.0, 52.0, -16.0);
const DESK_LAMP: Vec3 = Vec3::new(33.0, 23.6, -33.5);

/// A column of rising warm air.
#[derive(Clone, Copy)]
pub struct Updraft {
    pub base: Vec3,
    pub radius: f32,
    pub height: f32,
}

pub const UPDRAFTS: [Updraft; 2] = [
    Updraft { base: Vec3::new(37.0, 1.6, 2.0), radius: 5.0, height: 24.0 },
    Updraft { base: Vec3::new(-37.0, 1.6, -30.0), radius: 5.0, height: 22.0 },
];

impl Updraft {
    const LIFT: f32 = 9.0;

    fn wind_at(&self, p: Vec3) -> Vec3 {
        let offset = p - self.base;
        let edge = offset.with_y(0.0).length() / self.radius;
        if edge > 1.0 || !(0.0..self.height).contains(&offset.y) {
            return Vec3::ZERO;
        }
        Vec3::Y * Self::LIFT * (1.0 - edge * edge) * (1.0 - offset.y / self.height)
    }
}

/// Turning blades below the ceiling lamp: an obstacle, and the source of the sweeping shadows.
#[derive(Clone, Copy)]
pub struct Fan {
    pub angle: f32,
}

impl Fan {
    pub const HUB: Vec3 = Vec3::new(0.0, 29.0, 0.0);
    pub const BLADES: usize = 4;
    const BLADE_SIZE: Vec3 = Vec3::new(9.0, 0.25, 2.2);
    const TURNS_PER_SECOND: f32 = 0.13;

    /// Centre, size and rotation of every blade.
    pub fn blades(&self) -> impl Iterator<Item = (Vec3, Vec3, Quat)> + '_ {
        (0..Self::BLADES).map(|i| {
            let turn = Quat::from_rotation_y(self.angle + i as f32 / Self::BLADES as f32 * TAU);
            let center = Self::HUB + turn * Vec3::X * (Self::BLADE_SIZE.x * 0.5 + 1.2);
            (center, Self::BLADE_SIZE, turn * Quat::from_rotation_x(0.2))
        })
    }

    fn distance(&self, p: Vec3) -> f32 {
        self.blades()
            .map(|(center, size, rotation)| Shape::Box { center, half: size * 0.5, rotation }.distance(p))
            .fold(f32::INFINITY, f32::min)
    }
}

pub struct Room {
    pub level: Level,
    pub fan: Fan,
}

impl Room {
    pub fn new() -> Self {
        let (min, max) = (Vec3::new(-HALF_SIZE, 0.0, -HALF_SIZE), Vec3::new(HALF_SIZE, HEIGHT, HALF_SIZE));
        let mut level = Level::new(min, max);
        let mut rng = fastrand::Rng::with_seed(12);
        level.shell(FLOOR, WALL, CEILING, true);
        window_wall(&mut level);
        desk(&mut level, &mut rng);
        chair(&mut level, Vec3::new(13.0, 0.0, 17.0));
        bookcase(&mut level, &mut rng);
        bed(&mut level);
        book_arch(&mut level);
        mobile(&mut level);
        for updraft in UPDRAFTS {
            heater(&mut level, updraft.base);
        }
        level.rod(Fan::HUB, Fan::HUB.with_y(HEIGHT), 0.25, BRASS);
        level.cylinder(Fan::HUB - Vec3::Y * 0.7, 1.3, 1.4, BRASS);
        Self { level, fan: Fan { angle: 0.0 } }
    }

    pub fn update(&mut self, dt: f32) {
        self.fan.angle = (self.fan.angle + Fan::TURNS_PER_SECOND * TAU * dt) % TAU;
    }

    /// Distance to the nearest solid thing, moving or not.
    pub fn distance(&self, p: Vec3) -> f32 {
        self.level.world.distance(p).min(self.fan.distance(p))
    }

    pub fn normal(&self, p: Vec3) -> Vec3 {
        const STEP: f32 = 0.02;
        let slope = |axis: Vec3| self.distance(p + axis * STEP) - self.distance(p - axis * STEP);
        Vec3::new(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z)).normalize_or(Vec3::Y)
    }

    pub fn wind_at(&self, p: Vec3) -> Vec3 {
        UPDRAFTS.iter().map(|updraft| updraft.wind_at(p)).sum()
    }

    /// Lamps that belong to the room.
    pub fn lights(&self) -> [SpotLight; 4] {
        let window = Vec3::new(-HALF_SIZE, (WINDOW_BOTTOM + WINDOW_TOP) * 0.5, 0.0);
        let moon = SpotLight {
            position: MOON,
            direction: window - MOON,
            color: Vec3::new(0.42, 0.55, 0.95) * 5.5,
            range: 330.0,
            inner_degrees: 15.0,
            outer_degrees: 18.0,
            radius: 1.0,
            haze: 0.0042,
        };
        let ceiling = SpotLight {
            position: Vec3::new(0.0, HEIGHT - 0.6, 1.6),
            direction: Vec3::NEG_Y,
            color: Vec3::new(1.0, 0.90, 0.76) * 2.4,
            range: 90.0,
            inner_degrees: 52.0,
            outer_degrees: 70.0,
            radius: 0.35,
            haze: 0.0028,
        };
        let desk = SpotLight {
            position: DESK_LAMP - Vec3::Y * 0.4,
            direction: Vec3::new(-0.45, -1.0, 0.25),
            color: Vec3::new(1.0, 0.62, 0.28) * 4.0,
            range: 48.0,
            inner_degrees: 40.0,
            outer_degrees: 56.0,
            radius: 0.5,
            haze: 0.006,
        };
        let shelf = SpotLight {
            position: Vec3::new(-24.0, HEIGHT - 1.0, 26.0),
            direction: Vec3::new(0.75, -0.65, 0.5),
            color: Vec3::new(0.75, 0.45, 0.95) * 2.4,
            range: 70.0,
            inner_degrees: 22.0,
            outer_degrees: 38.0,
            radius: 0.3,
            haze: 0.004,
        };
        [moon, ceiling, desk, shelf]
    }
}

fn window_wall(level: &mut Level) {
    let x = -HALF_SIZE - 0.5;
    let none = Quat::IDENTITY;
    let mut panel = |y: (f32, f32), z: (f32, f32), thickness: f32, material: Material| {
        let center = Vec3::new(x, (y.0 + y.1) * 0.5, (z.0 + z.1) * 0.5);
        level.decor_block(center, Vec3::new(thickness, y.1 - y.0, z.1 - z.0), none, material);
    };
    let (w, bottom, top) = (WINDOW_HALF_WIDTH, WINDOW_BOTTOM, WINDOW_TOP);
    panel((0.0, bottom), (-HALF_SIZE, HALF_SIZE), 1.0, WALL);
    panel((top, HEIGHT), (-HALF_SIZE, HALF_SIZE), 1.0, WALL);
    panel((bottom, top), (-HALF_SIZE, -w), 1.0, WALL);
    panel((bottom, top), (w, HALF_SIZE), 1.0, WALL);
    for z in [-w, -w / 3.0, w / 3.0, w] {
        panel((bottom, top), (z - 0.35, z + 0.35), 1.4, FRAME);
    }
    for y in [bottom, (bottom + top) * 0.5, top] {
        panel((y - 0.35, y + 0.35), (-w, w), 1.4, FRAME);
    }
    level.block(Vec3::new(-HALF_SIZE + 0.9, bottom - 0.7, 0.0), Vec3::new(1.8, 0.6, w * 2.0 + 3.0), FRAME);
}

fn desk(level: &mut Level, rng: &mut fastrand::Rng) {
    const TOP: f32 = 13.0;
    let center = Vec3::new(22.0, 0.0, -32.0);
    level.block(center + Vec3::Y * (TOP - 0.6), Vec3::new(34.0, 1.2, 16.0), OAK);
    for (x, z) in [(-15.5, -6.5), (15.5, -6.5), (-15.5, 6.5), (15.5, 6.5)] {
        level.block(center + Vec3::new(x, (TOP - 1.2) * 0.5, z), Vec3::new(1.6, TOP - 1.2, 1.6), WALNUT);
    }
    let top = center + Vec3::Y * TOP;

    // Lamp: base, two arms and a shade.
    let foot = top + Vec3::new(15.0, 0.0, -5.0);
    let elbow = foot + Vec3::new(1.0, 7.5, -1.5);
    level.cylinder(foot, 1.9, 0.6, BRASS);
    level.rod(foot, elbow, 0.22, BRASS);
    level.rod(elbow, DESK_LAMP + Vec3::Y * 0.9, 0.22, BRASS);
    level.decor_sphere(DESK_LAMP + Vec3::Y * 0.9, 1.1, BRASS);

    // Mug with pencils.
    let mug = top + Vec3::new(-13.5, 0.0, -4.5);
    level.cylinder(mug, 1.7, 3.4, Material::new(Vec3::new(0.60, 0.16, 0.12)).rough(0.25));
    for (lean, color) in [(-0.7, 3), (0.1, 1), (0.8, 2)] {
        let tip = mug + Vec3::new(lean, 7.0, lean * 0.6);
        level.rod(mug + Vec3::Y, tip, 0.22, Material::new(BOOK_COLORS[color] * 1.6).rough(0.4));
    }
    book_pile(level, top + Vec3::new(-7.0, 0.0, -4.0), 3, rng);
    level.decor_block(
        top + Vec3::new(3.0, 0.04, 1.5),
        Vec3::new(5.0, 0.08, 7.0),
        Quat::from_rotation_y(0.2),
        Material::textured(Vec3::splat(0.8), Surface::Paper),
    );
}

fn chair(level: &mut Level, base: Vec3) {
    level.block(base + Vec3::Y * 7.6, Vec3::new(8.0, 0.8, 8.0), WALNUT);
    for (x, z) in [(-3.4, -3.4), (3.4, -3.4), (-3.4, 3.4), (3.4, 3.4)] {
        level.block(base + Vec3::new(x, 3.6, z), Vec3::new(0.8, 7.2, 0.8), WALNUT);
    }
}

fn bookcase(level: &mut Level, rng: &mut fastrand::Rng) {
    const DEPTH: f32 = 7.0;
    const HALF_WIDTH: f32 = 22.0;
    let z = HALF_SIZE - DEPTH * 0.5;
    for y in [0.4, 8.4, 16.4, 24.4] {
        level.block(Vec3::new(0.0, y, z), Vec3::new(HALF_WIDTH * 2.0, 0.8, DEPTH), WALNUT);
    }
    for x in [-HALF_WIDTH, 0.0, HALF_WIDTH] {
        level.block(Vec3::new(x, 12.4, z), Vec3::new(0.9, 24.8, DEPTH), WALNUT);
    }
    for shelf in 0..3 {
        let bottom = 0.8 + 8.0 * shelf as f32;
        for (start, end) in [(-HALF_WIDTH + 0.6, -0.6), (0.6, HALF_WIDTH - 0.6)] {
            let mut x = start;
            while x < end - 1.4 {
                let size = Vec3::new(0.7 + rng.f32() * 0.7, 4.8 + rng.f32() * 1.9, 4.4 + rng.f32() * 1.2);
                let center =
                    Vec3::new(x + size.x * 0.5, bottom + size.y * 0.5, HALF_SIZE - size.z * 0.5 - 0.6);
                level.decor_block(center, size, Quat::IDENTITY, book_cover(rng));
                x += size.x + 0.03 + if rng.f32() < 0.08 { 2.5 } else { 0.0 };
            }
            // One solid per row is plenty for collisions.
            level.world.add(Shape::Box {
                center: Vec3::new((start + end) * 0.5, bottom + 3.2, HALF_SIZE - 2.8),
                half: Vec3::new((end - start) * 0.5, 3.2, 2.6),
                rotation: Quat::IDENTITY,
            });
        }
    }
}

fn bed(level: &mut Level) {
    let center = Vec3::new(-31.0, 0.0, 27.0);
    level.block(center + Vec3::Y * 2.0, Vec3::new(28.0, 2.6, 18.0), WALNUT);
    level.block(center + Vec3::Y * 4.4, Vec3::new(27.0, 2.4, 17.0), CLOTH);
    level.block(Vec3::new(-HALF_SIZE + 0.7, 6.0, center.z), Vec3::new(1.4, 12.0, 19.0), WALNUT);
    for z in [-4.3, 4.3] {
        let pillow = Material::textured(Vec3::splat(0.62), Surface::Plaster).rough(1.0);
        let tilt = Quat::from_rotation_z(-0.25);
        level.rotated_block(center + Vec3::new(-9.5, 6.4, z), Vec3::new(5.0, 1.7, 7.4), tilt, pillow);
    }
}

/// Two piles of books with one lying across: the course goes through.
fn book_arch(level: &mut Level) {
    let center = Vec3::new(-8.0, 0.0, -7.0);
    let mut rng = fastrand::Rng::with_seed(5);
    for z in [-7.8, 7.8] {
        book_pile(level, center + Vec3::Z * z, 6, &mut rng);
    }
    let y = 6.0 * BOOK_HEIGHT;
    level.block(center + Vec3::Y * (y + 0.9), Vec3::new(6.0, 1.8, 22.0), book_cover(&mut rng));
}

const BOOK_HEIGHT: f32 = 1.8;

fn book_pile(level: &mut Level, base: Vec3, count: usize, rng: &mut fastrand::Rng) {
    for i in 0..count {
        let center = base + Vec3::Y * (i as f32 + 0.5) * BOOK_HEIGHT;
        let rotation = Quat::from_rotation_y((rng.f32() - 0.5) * 0.35);
        let size = Vec3::new(5.6 + rng.f32() * 0.8, BOOK_HEIGHT, 4.2 + rng.f32() * 0.6);
        level.rotated_block(center, size * Vec3::new(1.0, 0.72, 0.97), rotation, PAGES);
        let cover = book_cover(rng);
        let spine = center + rotation * Vec3::X * size.x * 0.5;
        level.decor_block(spine, Vec3::new(0.25, BOOK_HEIGHT, size.z), rotation, cover);
        for side in [-1.0, 1.0] {
            let board = center + Vec3::Y * side * (BOOK_HEIGHT * 0.5 - 0.13);
            level.decor_block(board, Vec3::new(size.x + 0.2, 0.25, size.z), rotation, cover);
        }
    }
}

fn book_cover(rng: &mut fastrand::Rng) -> Material {
    let color = BOOK_COLORS[rng.usize(..BOOK_COLORS.len())] * (0.8 + 0.5 * rng.f32());
    Material::new(color).rough(0.55)
}

/// Planets hanging from the ceiling.
fn mobile(level: &mut Level) {
    for (x, z, y, radius, color) in [
        (24.0, 20.0, 25.0, 2.0, Vec3::new(0.70, 0.42, 0.20)),
        (17.0, -8.0, 24.0, 1.5, Vec3::new(0.25, 0.42, 0.70)),
        (-24.0, -14.0, 25.0, 1.8, Vec3::new(0.60, 0.52, 0.36)),
    ] {
        let center = Vec3::new(x, y, z);
        level.rod(center, center.with_y(HEIGHT), 0.06, STEEL);
        // A capsule of almost no length is a sphere.
        level.world.add(Shape::Capsule { a: center, b: center + Vec3::Y * 0.01, radius });
        level.decor_sphere(center, radius, Material::textured(color, Surface::Plaster).rough(0.7));
    }
}

fn heater(level: &mut Level, base: Vec3) {
    let center = base.with_y(0.8);
    level.block(center, Vec3::new(8.0, 1.6, 8.0), STEEL);
    let glow = Material::new(Vec3::new(1.0, 0.28, 0.06)).glow(1.6);
    for i in -3..=3 {
        let offset = Vec3::new(i as f32, 0.83, 0.0);
        level.decor_block(center + offset, Vec3::new(0.35, 0.08, 6.6), Quat::IDENTITY, glow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_air_rises_only_above_the_heaters() {
        let room = Room::new();
        let base = UPDRAFTS[0].base;
        assert!(room.wind_at(base + Vec3::Y * 3.0).y > 4.0);
        assert_eq!(room.wind_at(base + Vec3::new(20.0, 3.0, 0.0)), Vec3::ZERO);
    }

    #[test]
    fn fan_blades_move() {
        let mut room = Room::new();
        let (tip, ..) = room.fan.blades().next().unwrap();
        assert!(room.distance(tip) < 0.0);
        room.update(1.0);
        assert!(room.distance(tip) > 0.5);
    }
}
