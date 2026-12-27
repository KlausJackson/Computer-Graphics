//! The workshop: what it contains and where things are.

use engine::{
    gfx::{Material, Surface},
    glam::{Quat, Vec3},
    level::Level,
};

pub const HALF_SIZE: f32 = 20.0;
pub const HEIGHT: f32 = 15.0;
/// The way out, in the middle of the ceiling.
pub const VENT: Vec3 = Vec3::new(0.0, HEIGHT, 0.0);
pub const SPIDER_START: Vec3 = Vec3::new(2.0, 0.5, 15.0);

const FLOOR: Material = Material::textured(Vec3::new(0.40, 0.39, 0.38), Surface::Tiles).rough(0.45);
const WALL: Material = Material::textured(Vec3::new(0.46, 0.44, 0.41), Surface::Plaster).rough(0.9);
const CEILING: Material = Material::textured(Vec3::new(0.36, 0.36, 0.37), Surface::Plaster).rough(0.95);
const WOOD: Material = Material::textured(Vec3::new(0.50, 0.31, 0.17), Surface::Wood).rough(0.6);
const DARK_WOOD: Material = Material::textured(Vec3::new(0.30, 0.19, 0.12), Surface::Wood).rough(0.6);
const CARDBOARD: Material = Material::textured(Vec3::new(0.56, 0.41, 0.26), Surface::Cardboard).rough(0.9);
const STEEL: Material = Material::metal(Vec3::new(0.42, 0.44, 0.47));
const COPPER: Material = Material::metal(Vec3::new(0.72, 0.40, 0.25));
const PAINTED: Material = Material::metal(Vec3::new(0.45, 0.10, 0.07));

/// The furniture is fixed; `seed` only changes where the boxes are piled.
pub fn build(seed: u64) -> Level {
    let mut level =
        Level::new(Vec3::new(-HALF_SIZE, 0.0, -HALF_SIZE), Vec3::new(HALF_SIZE, HEIGHT, HALF_SIZE));
    level.shell(FLOOR, WALL, CEILING, false);
    workbench(&mut level, Vec3::new(-6.0, 0.0, -12.0));
    shelves(&mut level);
    boiler(&mut level, Vec3::new(12.5, 0.0, -14.5));
    structure(&mut level);
    boxes(&mut level, &mut fastrand::Rng::with_seed(seed));
    level
}

fn workbench(level: &mut Level, at: Vec3) {
    const TOP: f32 = 4.4;
    level.block(at + Vec3::Y * (TOP - 0.3), Vec3::new(12.0, 0.6, 5.5), WOOD);
    for (x, z) in [(-5.4, -2.2), (5.4, -2.2), (-5.4, 2.2), (5.4, 2.2)] {
        let half = (TOP - 0.6) * 0.5;
        level.block(at + Vec3::new(x, half, z), Vec3::new(0.7, half * 2.0, 0.7), DARK_WOOD);
    }
    let top = at + Vec3::Y * TOP;
    level.block(top + Vec3::new(-3.6, 0.8, -0.8), Vec3::new(3.2, 1.6, 1.8), PAINTED);
    level.decor_rod(top + Vec3::new(-4.4, 1.8, -0.8), top + Vec3::new(-2.8, 1.8, -0.8), 0.09, STEEL);
    level.cylinder(top + Vec3::new(1.2, 0.0, -1.4), 0.75, 1.7, STEEL);
    level.cylinder(top + Vec3::new(3.0, 0.0, -1.2), 0.75, 1.7, COPPER);
    let plank_tilt = Quat::from_rotation_y(0.35);
    level.rotated_block(top + Vec3::new(2.6, 0.15, 1.2), Vec3::new(4.2, 0.3, 0.9), plank_tilt, DARK_WOOD);
}

fn shelves(level: &mut Level) {
    const X: f32 = HALF_SIZE - 2.0;
    for y in [3.4, 7.0, 10.6] {
        level.block(Vec3::new(X, y, 2.0), Vec3::new(4.0, 0.35, 14.0), WOOD);
    }
    for z in [-4.7, 8.7] {
        level.block(Vec3::new(X - 1.7, 5.4, z), Vec3::new(0.5, 10.8, 0.5), STEEL);
        level.block(Vec3::new(X + 1.7, 5.4, z), Vec3::new(0.5, 10.8, 0.5), STEEL);
    }
    level.block(Vec3::new(X, 4.5, -2.0), Vec3::new(2.4, 1.8, 2.6), CARDBOARD);
    level.block(Vec3::new(X, 4.3, 5.6), Vec3::new(2.6, 1.5, 3.0), PAINTED);
    level.block(Vec3::new(X, 8.0, 1.2), Vec3::new(2.4, 1.6, 2.4), CARDBOARD);
    level.cylinder(Vec3::new(X, 7.17, 6.0), 0.9, 1.7, COPPER);
}

fn boiler(level: &mut Level, base: Vec3) {
    level.cylinder(base, 2.8, 8.0, PAINTED);
    for y in [0.4, 3.9, 7.6] {
        level.decor_rod(base + Vec3::Y * y, base + Vec3::Y * (y + 0.3), 2.9, STEEL);
    }
    level.cylinder(base + Vec3::Y * 8.0, 0.8, HEIGHT - 8.0, COPPER);
}

fn structure(level: &mut Level) {
    for (x, z) in [(7.0, 5.0), (-8.0, 2.0)] {
        level.block(Vec3::new(x, HEIGHT * 0.5, z), Vec3::new(1.8, HEIGHT, 1.8), WALL);
        level.block(Vec3::new(x, 0.4, z), Vec3::new(2.4, 0.8, 2.4), FLOOR);
    }
    // Pipes to run along, and a crate hanging on a chain.
    level.rod(Vec3::new(-HALF_SIZE, 12.6, -5.0), Vec3::new(HALF_SIZE, 12.6, -5.0), 0.4, COPPER);
    level.rod(Vec3::new(-6.0, 12.6, -HALF_SIZE), Vec3::new(-6.0, 12.6, HALF_SIZE), 0.3, STEEL);
    level.rod(Vec3::new(-HALF_SIZE, 0.0, -3.0), Vec3::new(-HALF_SIZE, HEIGHT, -3.0), 0.7, STEEL);
    let hanging = Vec3::new(0.0, 7.6, 11.0);
    level.rod(hanging, Vec3::new(0.0, HEIGHT, 11.0), 0.12, STEEL);
    let turned = Quat::from_rotation_y(0.4);
    level.rotated_block(hanging, Vec3::new(3.6, 2.6, 3.6), turned, DARK_WOOD);
}

fn boxes(level: &mut Level, rng: &mut fastrand::Rng) {
    // Each pile gets its own spot, clear of the start and of the other furniture.
    for spot in [
        Vec3::new(-14.0, 0.0, 11.0),
        Vec3::new(11.0, 0.0, 13.5),
        Vec3::new(-14.5, 0.0, 3.5),
        Vec3::new(3.0, 0.0, -3.0),
    ] {
        let mut y = 0.0;
        for layer in 0..rng.u32(1..=3) {
            let shrink = 1.0 - 0.22 * layer as f32;
            let size = Vec3::new(3.4 + rng.f32(), 2.0 + rng.f32() * 0.8, 3.2 + rng.f32()) * shrink;
            let jitter = Vec3::new(rng.f32() - 0.5, 0.0, rng.f32() - 0.5) * 0.8;
            let rotation = Quat::from_rotation_y((rng.f32() - 0.5) * 0.7);
            let material = if rng.f32() < 0.6 { CARDBOARD } else { WOOD };
            level.rotated_block(spot + jitter + Vec3::Y * (y + size.y * 0.5), size, rotation, material);
            y += size.y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_and_vent_are_reachable_for_any_seed() {
        for seed in 0..50 {
            let world = build(seed).world;
            assert!(world.distance(SPIDER_START) > 0.4, "seed {seed}");
            assert!(world.distance(VENT - Vec3::Y * 0.6) > 0.5, "seed {seed}");
        }
    }
}
