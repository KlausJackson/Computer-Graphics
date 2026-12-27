//! Folds the paper and draws the race.

use engine::{
    gfx::{GlowLight, Layer, Material, MeshData, MeshId, Renderer, Scene, SpotLight, Surface},
    glam::{Mat4, Quat, Vec3},
    math::{look_rotation, segment_transform},
};

use crate::{
    course::GATE_RADIUS,
    race::{Plane, Race, State},
    room::{Fan, HEIGHT, MOON, UPDRAFTS},
};

const GOLD: Vec3 = Vec3::new(1.0, 0.72, 0.18);
const NEXT_GATE: Vec3 = Vec3::new(0.25, 0.95, 1.0);
const FOLLOW_SPOT: Vec3 = Vec3::new(10.0, HEIGHT - 1.0, 33.0);

pub struct Models {
    plane: MeshId,
    star: MeshId,
}

impl Models {
    pub fn new(gfx: &mut Renderer) -> Self {
        Self { plane: gfx.upload(&folded_plane()), star: gfx.upload(&origami_star()) }
    }

    /// `focus` is the plane that the camera and the follow spot are on.
    pub fn draw(&self, race: &Race, focus: usize, time: f32, scene: &mut Scene) {
        scene.ambient_sky = Vec3::new(0.020, 0.023, 0.032);
        scene.ambient_ground = Vec3::new(0.017, 0.014, 0.012);
        scene.spots.extend(race.room.lights());
        scene.spots.push(follow_spot(race.planes[focus].flight.position));

        race.room.level.draw(scene);
        draw_fan(&race.room.fan, scene);
        draw_sky(scene);
        draw_updrafts(time, scene);
        for plane in &race.planes {
            self.draw_plane(plane, scene);
        }
        draw_gates(race, &race.planes[focus], time, scene);
        self.draw_stars(race, time, scene);
        race.particles.draw(scene);
    }

    fn draw_plane(&self, plane: &Plane, scene: &mut Scene) {
        let position = plane.flight.position;
        let paper = Material::textured(plane.color, Surface::Paper).rough(0.8).translucent(0.45).glow(0.05);
        let transform = match plane.state {
            State::Flying => Mat4::from_rotation_translation(plane.flight.rotation(), position),
            State::Crumpled { .. } => {
                let squeezed = Vec3::new(0.75, 1.6, 0.55);
                Mat4::from_scale_rotation_translation(squeezed, plane.tumble, position)
            }
        };
        scene.draw(self.plane, transform, paper);
        let strength = if plane.flight.is_boosting() { 1.6 } else { 0.5 };
        scene.glows.push(GlowLight { position, color: plane.color * strength, range: 9.0 });

        for (i, pair) in plane.trail.windows(2).enumerate() {
            let fade = (i + 1) as f32 / plane.trail.len() as f32;
            let ribbon = segment_transform(pair[0], pair[1], 0.045 * fade);
            let material = Material::new(plane.color).glow(0.8 * strength * fade);
            scene.draw_in(Layer::Unshadowed, scene.primitives.cylinder, ribbon, material);
        }
    }

    fn draw_stars(&self, race: &Race, time: f32, scene: &mut Scene) {
        for star in race.stars.iter().filter(|star| star.hidden <= 0.0) {
            let transform = Mat4::from_scale_rotation_translation(
                Vec3::splat(0.75),
                Quat::from_rotation_y(time * 2.0),
                star.position + Vec3::Y * 0.2 * (time * 2.5 + star.position.x).sin(),
            );
            let paper = Material::textured(GOLD, Surface::Paper).rough(0.35).glow(0.7);
            scene.draw(self.star, transform, paper);
            scene.glows.push(GlowLight { position: star.position, color: GOLD * 0.8, range: 6.0 });
        }
    }
}

/// A classic dart, nose towards -Z. Paper is shaded from both sides, so every fold is a single sheet.
fn folded_plane() -> MeshData {
    let mut mesh = MeshData::default();
    let nose = Vec3::new(0.0, 0.0, -1.35);
    let keel = Vec3::new(0.0, -0.46, 0.82);
    for side in [-1.0, 1.0] {
        let point = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
        let spine = point(0.06, 0.02, 0.92);
        let crease = point(0.56, 0.10, 0.74);
        let tip = point(1.02, 0.27, 1.0);
        mesh.add_triangle([nose, spine, crease], Vec3::splat(0.95));
        mesh.add_triangle([nose, crease, tip], Vec3::ONE);
        mesh.add_triangle([nose, spine, keel], Vec3::splat(0.80));
        // The folded-over flap that lies on top of the wing.
        let flap = [nose + Vec3::Y * 0.012, point(0.05, 0.05, 0.12), point(0.42, 0.115, 0.22)];
        mesh.add_triangle(flap, Vec3::splat(0.86));
    }
    mesh
}

/// Five-pointed star, raised in the middle.
fn origami_star() -> MeshData {
    let mut mesh = MeshData::default();
    let corner = |i: usize| {
        let radius = if i.is_multiple_of(2) { 1.0 } else { 0.42 };
        let (sin, cos) = (i as f32 / 10.0 * std::f32::consts::TAU).sin_cos();
        Vec3::new(sin * radius, cos * radius, 0.0)
    };
    for front in [-0.3, 0.3] {
        for i in 0..10 {
            let shade = if i % 2 == 0 { 1.0 } else { 0.75 };
            mesh.add_triangle([Vec3::Z * front, corner(i), corner((i + 1) % 10)], Vec3::splat(shade));
        }
    }
    mesh
}

/// Narrow beam that keeps the plane in view and throws its shadow onto the walls.
fn follow_spot(target: Vec3) -> SpotLight {
    SpotLight {
        position: FOLLOW_SPOT,
        direction: target - FOLLOW_SPOT,
        color: Vec3::new(1.0, 0.97, 0.90) * 6.0,
        range: 130.0,
        inner_degrees: 5.0,
        outer_degrees: 9.0,
        radius: 0.12,
        haze: 0.006,
    }
}

fn draw_fan(fan: &Fan, scene: &mut Scene) {
    let wood = Material::textured(Vec3::new(0.35, 0.23, 0.14), Surface::Wood).rough(0.5);
    for (center, size, rotation) in fan.blades() {
        let transform = Mat4::from_scale_rotation_translation(size, rotation, center);
        scene.draw(scene.primitives.cube, transform, wood);
    }
    let bulb = Vec3::new(0.0, HEIGHT, 1.6);
    let transform = Mat4::from_translation(bulb) * Mat4::from_scale(Vec3::new(1.0, 0.45, 1.0));
    let glass = Material::new(Vec3::new(1.0, 0.88, 0.70)).glow(5.0);
    scene.draw_in(Layer::Unshadowed, scene.primitives.sphere, transform, glass);
}

/// What can be seen through the window. It casts no shadow, or it would block the moonlight.
fn draw_sky(scene: &mut Scene) {
    let backdrop =
        Mat4::from_translation(Vec3::new(-150.0, 30.0, 0.0)) * Mat4::from_scale(Vec3::new(1.0, 260.0, 380.0));
    let night = Material::new(Vec3::new(0.012, 0.022, 0.055)).glow(1.0).rough(1.0);
    scene.draw_in(Layer::Unshadowed, scene.primitives.cube, backdrop, night);
    let moon = Mat4::from_translation(MOON) * Mat4::from_scale(Vec3::splat(6.0));
    let glow = Material::new(Vec3::new(0.80, 0.88, 1.0)).glow(2.2);
    scene.draw_in(Layer::Unshadowed, scene.primitives.sphere, moon, glow);
}

fn draw_updrafts(time: f32, scene: &mut Scene) {
    for updraft in UPDRAFTS {
        let color = Vec3::new(1.0, 0.35, 0.10);
        scene.glows.push(GlowLight { position: updraft.base + Vec3::Y * 1.5, color, range: 16.0 });
        // Faint rings drift upwards to show where the lift is.
        for i in 0..4 {
            let t = (time * 0.25 + i as f32 / 4.0).fract();
            let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            let transform = Mat4::from_scale_rotation_translation(
                Vec3::splat(updraft.radius * (0.7 + 0.2 * t)),
                flat,
                updraft.base + Vec3::Y * updraft.height * t,
            );
            let material = Material::new(color).glow(0.16 * (1.0 - t));
            scene.draw_in(Layer::Additive, scene.primitives.ring, transform, material);
        }
    }
}

fn draw_gates(race: &Race, focus: &Plane, time: f32, scene: &mut Scene) {
    let gates = &race.course.gates;
    let next = focus.gates_passed % gates.len();
    for (i, gate) in gates.iter().enumerate() {
        let steps_ahead = (i + gates.len() - next) % gates.len();
        let (color, glow) = match steps_ahead {
            0 => (NEXT_GATE, 3.2 + 1.2 * (time * 5.0).sin()),
            1 => (NEXT_GATE * 0.8, 0.6),
            _ => (Vec3::splat(0.5), 0.05),
        };
        let transform = Mat4::from_scale_rotation_translation(
            Vec3::splat(GATE_RADIUS),
            look_rotation(gate.direction, Vec3::Y),
            gate.position,
        );
        scene.draw(scene.primitives.ring, transform, Material::new(color).rough(0.4).glow(glow));
        if steps_ahead == 0 {
            scene.glows.push(GlowLight { position: gate.position, color: color * 0.9, range: 12.0 });
        }
    }
}
