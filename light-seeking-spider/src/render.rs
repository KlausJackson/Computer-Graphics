//! Meshes of the creatures and how a [`Hunt`] is drawn.

use std::f32::consts::{PI, TAU};

use engine::{
    gfx::{GlowLight, Layer, Material, MeshData, MeshId, Renderer, Scene, SpotLight, Surface, MAX_SPOTS},
    glam::{Mat4, Quat, Vec3},
    math::{look_rotation, random_unit_vector, segment_transform},
};

use crate::{
    bots::{Bot, Kind, Mode},
    combat::WEB_SPEED,
    game::Hunt,
    lamps::Lamp,
    legs::{FEMUR, TARSUS, TIBIA},
    prey::Fly,
    room::VENT,
    spider::Spider,
};

const DARK_FUR: Vec3 = Vec3::new(0.13, 0.085, 0.055);
const LIGHT_FUR: Vec3 = Vec3::new(0.55, 0.36, 0.19);

const FUR: Material = Material::textured(Vec3::ONE, Surface::Fur).rough(0.75);
const EYE: Material = Material::new(Vec3::new(0.02, 0.02, 0.025)).rough(0.1);
const FANG: Material = Material::new(Vec3::new(0.10, 0.03, 0.02)).rough(0.2);
const SILK: Material = Material::new(Vec3::new(0.85, 0.88, 0.92)).rough(0.4).glow(0.08);
const SHELL: Material = Material::metal(Vec3::new(0.55, 0.57, 0.60));
const DARK_METAL: Material = Material::metal(Vec3::new(0.13, 0.13, 0.15));
const RUBBER: Material = Material::new(Vec3::new(0.05, 0.05, 0.055)).rough(0.85);

pub struct Models {
    abdomen: MeshId,
    head: MeshId,
    femur: MeshId,
    tibia: MeshId,
    tarsus: MeshId,
}

impl Models {
    pub fn new(gfx: &mut Renderer) -> Self {
        let mut rng = fastrand::Rng::with_seed(4);
        let mut segment = |length: f32, thick: f32, thin: f32, hairs: usize| {
            gfx.upload(&leg_segment(length, thick, thin, hairs, &mut rng))
        };
        let femur = segment(FEMUR, 0.075, 0.055, 130);
        let tibia = segment(TIBIA, 0.058, 0.038, 150);
        let tarsus = segment(TARSUS, 0.036, 0.012, 80);
        let abdomen = hairy_ellipsoid(Vec3::new(0.40, 0.36, 0.56), 2600, 0.11, abdomen_color, &mut rng);
        let head = hairy_ellipsoid(Vec3::new(0.29, 0.19, 0.38), 900, 0.06, head_color, &mut rng);
        Self { abdomen: gfx.upload(&abdomen), head: gfx.upload(&head), femur, tibia, tarsus }
    }

    pub fn draw(&self, hunt: &Hunt, time: f32, scene: &mut Scene) {
        scene.ambient_sky = Vec3::new(0.022, 0.026, 0.036);
        scene.ambient_ground = Vec3::new(0.016, 0.014, 0.013);
        hunt.level.draw(scene);
        self.draw_spider(&hunt.spider, hunt, time, scene);
        for lamp in &hunt.lamps {
            draw_lamp(lamp, time, scene);
        }
        for bot in &hunt.bots {
            draw_bot(bot, time, scene);
        }
        for fly in hunt.flies.iter().filter(|fly| fly.is_alive()) {
            draw_fly(fly, time, scene);
        }
        draw_projectiles(hunt, scene);
        draw_vent(hunt, time, scene);
        hunt.particles.draw(scene);
    }

    fn draw_spider(&self, spider: &Spider, hunt: &Hunt, time: f32, scene: &mut Scene) {
        let pose = spider.pose();
        let breath = 1.0 + 0.012 * (time * 2.6).sin();
        let body = Mat4::from_rotation_translation(pose.rotation, pose.position);
        let part = |offset: Vec3, tilt: f32| {
            body * Mat4::from_rotation_translation(Quat::from_rotation_x(tilt), offset)
        };
        let abdomen = part(Vec3::new(0.0, 0.10, 0.74), 0.12) * Mat4::from_scale(Vec3::splat(breath));
        scene.draw(self.abdomen, abdomen, FUR);
        scene.draw(self.head, part(Vec3::new(0.0, 0.0, -0.08), 0.05), FUR);

        let sphere = scene.primitives.sphere;
        for (x, y, z, radius) in [
            (0.055, 0.105, -0.405, 0.047),
            (0.15, 0.115, -0.355, 0.032),
            (0.075, 0.175, -0.31, 0.035),
            (0.17, 0.17, -0.25, 0.028),
        ] {
            for side in [-1.0, 1.0] {
                let transform = body
                    * Mat4::from_translation(Vec3::new(side * x, y, z))
                    * Mat4::from_scale(Vec3::splat(radius));
                scene.draw(sphere, transform, EYE);
            }
        }
        for side in [-1.0, 1.0] {
            // Chelicerae with fangs, and the short feelers beside them.
            let local = |x: f32, y: f32, z: f32| pose.point(Vec3::new(side * x, y, z));
            let sway = 0.03 * (time * 5.0 + side).sin();
            let (jaw, chin) = (local(0.075, -0.02, -0.38), local(0.07, -0.21, -0.47));
            scene.draw(self.femur, scaled_segment(jaw, chin, FEMUR), FUR);
            let fang = segment_transform(chin, local(0.03, -0.33, -0.42), 0.028);
            scene.draw(scene.primitives.cone, fang, FANG);
            let elbow = local(0.24, 0.08 + sway, -0.62);
            scene.draw(self.tibia, scaled_segment(local(0.15, -0.05, -0.34), elbow, TIBIA), FUR);
            scene.draw(self.tarsus, scaled_segment(elbow, local(0.17, -0.27 + sway, -0.80), TARSUS), FUR);
            let spinneret = segment_transform(local(0.05, 0.05, 1.24), local(0.07, 0.03, 1.40), 0.035);
            scene.draw(scene.primitives.cone, spinneret, FANG);
        }
        for [hip, knee, ankle, foot] in spider.legs.joints(&pose) {
            scene.draw(self.femur, scaled_segment(hip, knee, FEMUR), FUR);
            scene.draw(self.tibia, scaled_segment(knee, ankle, TIBIA), FUR);
            scene.draw(self.tarsus, scaled_segment(ankle, foot, TARSUS), FUR);
        }

        // The spider glows faintly with the light it has swallowed.
        let swallowed: Vec3 = hunt.lamps.iter().map(|lamp| lamp.color * (1.0 - lamp.energy)).sum();
        scene.glows.push(GlowLight {
            position: pose.point(Vec3::new(0.0, 1.0, 0.4)),
            color: Vec3::new(0.10, 0.11, 0.13) + swallowed * 0.10,
            range: 7.0,
        });
        if let Some(anchor) = spider.zip_anchor() {
            let start = pose.point(Vec3::new(0.0, 0.05, 1.3));
            let thread = segment_transform(start, anchor, 0.018);
            scene.draw_in(Layer::Unshadowed, scene.primitives.cylinder, thread, SILK);
        }
    }
}

/// Like [`segment_transform`], for a mesh that already has its real thickness and `length`.
fn scaled_segment(a: Vec3, b: Vec3, length: f32) -> Mat4 {
    segment_transform(a, b, 1.0) * Mat4::from_scale(Vec3::new(1.0, 1.0 / length, 1.0))
}

fn leg_segment(length: f32, thick: f32, thin: f32, hairs: usize, rng: &mut fastrand::Rng) -> MeshData {
    // Pale rings near both joints, like a tarantula's.
    let color = |p: Vec3| {
        let t = p.y / length;
        let ring = (1.0 - ((t - 0.88) / 0.10).abs()).max(1.0 - ((t - 0.05) / 0.07).abs()).clamp(0.0, 1.0);
        DARK_FUR.lerp(LIGHT_FUR, ring)
    };
    let mut mesh = MeshData::frustum(thick, thin, length, 10);
    let joint = Mat4::from_scale(Vec3::splat(thick * 1.12));
    mesh.merge(&MeshData::sphere(6, 10).transformed(joint));
    let mut mesh = mesh.colored(color);
    for _ in 0..hairs {
        let t = rng.f32();
        let (sin, cos) = (rng.f32() * TAU).sin_cos();
        let out = Vec3::new(cos, 0.0, sin);
        let root = out * (thick + (thin - thick) * t) * 0.95 + Vec3::Y * t * length;
        let tip = root + (out + Vec3::Y * 0.9) * (0.045 + 0.05 * rng.f32());
        mesh.add_hair(root, tip, 0.004, out, color(root) * 1.3);
    }
    mesh
}

fn hairy_ellipsoid(
    radii: Vec3,
    hairs: usize,
    hair_length: f32,
    color: fn(Vec3) -> Vec3,
    rng: &mut fastrand::Rng,
) -> MeshData {
    let mut mesh =
        MeshData::sphere(24, 32).transformed(Mat4::from_scale(radii)).colored(|p| color(p / radii));
    for _ in 0..hairs {
        let unit = random_unit_vector(rng);
        let normal = (unit / radii).normalize();
        // Hairs lie back towards the tail (+Z).
        let direction = (normal + Vec3::Z * 0.9 + random_unit_vector(rng) * 0.25).normalize();
        let root = unit * radii * 0.985;
        let tip = root + direction * hair_length * (0.6 + 0.6 * rng.f32());
        mesh.add_hair(root, tip, 0.005, normal, color(unit) * 1.35);
    }
    mesh
}

/// `p` is on the unit sphere: chevrons along the back, darker flanks.
fn abdomen_color(p: Vec3) -> Vec3 {
    let along = p.z * 4.2 + p.x.abs() * 3.0;
    let chevron = ((along * PI).sin() * 3.0).clamp(0.0, 1.0);
    let on_back = (p.y * 2.2 - 0.2).clamp(0.0, 1.0) * (1.0 - p.x.abs() * 1.5).clamp(0.0, 1.0);
    DARK_FUR.lerp(LIGHT_FUR, chevron * on_back)
}

/// `p` is on the unit sphere: a pale rim and rays from the centre.
fn head_color(p: Vec3) -> Vec3 {
    let rays = ((p.x.atan2(p.z) * 8.0).sin() * 0.5 + 0.5) * 0.35;
    let rim = ((1.0 - p.y).clamp(0.0, 1.0) * 1.2 - 0.5).clamp(0.0, 0.7);
    DARK_FUR.lerp(LIGHT_FUR, if p.y > -0.2 { rays.max(rim) } else { 0.1 })
}

fn draw_lamp(lamp: &Lamp, time: f32, scene: &mut Scene) {
    let light = lamp.light(time);
    let brightness = lamp.brightness(time);
    // The housing sits behind the bulb, so that it does not block the light.
    let back = lamp.position - light.direction * 0.9;
    let housing = segment_transform(back - light.direction * 0.9, back + light.direction * 0.35, 0.55);
    scene.draw(scene.primitives.cylinder, housing, DARK_METAL);
    let bulb = Mat4::from_translation(back + light.direction * 0.5) * Mat4::from_scale(Vec3::splat(0.42));
    let glass = Material::new(lamp.color * 0.8 + 0.05).rough(0.2).glow(9.0 * brightness);
    scene.draw_in(Layer::Unshadowed, scene.primitives.sphere, bulb, glass);
    if lamp.is_lit() {
        scene.spots.push(light);
        let color = lamp.color * brightness * 1.5;
        scene.glows.push(GlowLight { position: lamp.position, color, range: 7.0 });
    }
}

fn draw_bot(bot: &Bot, time: f32, scene: &mut Scene) {
    let status = match bot.mode {
        Mode::Patrol => Vec3::new(0.2, 0.8, 1.0),
        Mode::Search { .. } => Vec3::new(1.0, 0.55, 0.05),
        Mode::Chase { .. } => Vec3::new(1.0, 0.06, 0.03),
        Mode::Webbed { .. } => Vec3::splat(0.03),
    };
    let lens = Material::new(status).glow(5.0);
    match bot.kind {
        Kind::Drone => draw_drone(bot, lens, time, scene),
        Kind::Rover => draw_rover(bot, lens, scene),
    }
    if bot.is_webbed() {
        draw_cocoon(bot, scene);
    } else if scene.spots.len() < MAX_SPOTS {
        scene.spots.push(bot.torch());
    }
}

/// Eyeball with a lens that looks along the bot's gaze.
fn draw_head(center: Vec3, radius: f32, gaze: Vec3, lens: Material, scene: &mut Scene) {
    let ball = Mat4::from_translation(center) * Mat4::from_scale(Vec3::splat(radius));
    scene.draw(scene.primitives.sphere, ball, SHELL);
    let barrel =
        segment_transform(center + gaze * radius * 0.7, center + gaze * radius * 1.25, radius * 0.55);
    scene.draw(scene.primitives.cylinder, barrel, DARK_METAL);
    let glass = segment_transform(center + gaze * radius * 1.2, center + gaze * radius * 1.3, radius * 0.45);
    scene.draw_in(Layer::Unshadowed, scene.primitives.cylinder, glass, lens);
}

fn draw_drone(bot: &Bot, lens: Material, time: f32, scene: &mut Scene) {
    let yaw = look_rotation(bot.gaze.with_y(0.0), Vec3::Y);
    // Lean into the direction of travel.
    let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y * 9.0 + bot.velocity).normalize_or(Vec3::Y));
    let bob = Vec3::Y * 0.06 * (time * 3.0 + bot.position.x).sin();
    let frame = Mat4::from_rotation_translation(lean * yaw, bot.position + bob);
    draw_head(bot.position + bob, 0.40, bot.gaze, lens, scene);

    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let hub = frame.transform_point3(Vec3::new(x * 0.72, 0.22, z * 0.72));
        let shoulder = frame.transform_point3(Vec3::new(x * 0.2, 0.2, z * 0.2));
        scene.draw(scene.primitives.cylinder, segment_transform(shoulder, hub, 0.05), DARK_METAL);
        let motor = segment_transform(hub - Vec3::Y * 0.1, hub + Vec3::Y * 0.1, 0.1);
        scene.draw(scene.primitives.cylinder, motor, SHELL);
        let at_hub = Mat4::from_rotation_translation(lean, hub + Vec3::Y * 0.02);
        let guard = Mat4::from_rotation_x(PI / 2.0) * Mat4::from_scale(Vec3::new(0.42, 0.42, 0.7));
        scene.draw(scene.primitives.ring, at_hub * guard, RUBBER);
        let spin = if bot.is_webbed() { 0.4 } else { time * 45.0 * x * z };
        let blade = Mat4::from_rotation_translation(Quat::from_rotation_y(spin), Vec3::Y * 0.1)
            * Mat4::from_scale(Vec3::new(0.78, 0.015, 0.08));
        scene.draw(scene.primitives.cube, at_hub * blade, DARK_METAL);
    }
}

fn draw_rover(bot: &Bot, lens: Material, scene: &mut Scene) {
    let heading = if bot.velocity.length() > 0.3 { bot.velocity } else { bot.gaze };
    let base = Mat4::from_rotation_translation(look_rotation(heading.with_y(0.0), Vec3::Y), bot.position);
    let mut block = |center: Vec3, size: Vec3, material: Material| {
        let transform = base * Mat4::from_translation(center) * Mat4::from_scale(size);
        scene.draw(scene.primitives.cube, transform, material);
    };
    block(Vec3::new(0.0, -0.25, 0.0), Vec3::new(0.95, 0.35, 1.5), SHELL);
    block(Vec3::new(0.0, -0.02, 0.15), Vec3::new(0.7, 0.2, 0.9), DARK_METAL);
    for side in [-1.0, 1.0] {
        for z in [-0.5, 0.0, 0.5] {
            let point = |x: f32| base.transform_point3(Vec3::new(side * x, -0.47, z));
            let wheel = segment_transform(point(0.48), point(0.72), 0.27);
            scene.draw(scene.primitives.cylinder, wheel, RUBBER);
        }
    }
    let neck = segment_transform(bot.position, bot.position + Vec3::Y * 0.35, 0.12);
    scene.draw(scene.primitives.cylinder, neck, DARK_METAL);
    draw_head(bot.position + Vec3::Y * 0.5, 0.33, bot.gaze, lens, scene);
}

fn draw_cocoon(bot: &Bot, scene: &mut Scene) {
    let mut rng = fastrand::Rng::with_seed(9);
    for _ in 0..34 {
        let a = random_unit_vector(&mut rng) * 0.85;
        let b = random_unit_vector(&mut rng) * 0.85;
        let thread = segment_transform(bot.position + a, bot.position + b, 0.02);
        scene.draw(scene.primitives.cylinder, thread, SILK);
    }
}

fn draw_fly(fly: &Fly, time: f32, scene: &mut Scene) {
    let body = Mat4::from_rotation_translation(look_rotation(fly.velocity, Vec3::Y), fly.position);
    let shape = Mat4::from_scale(Vec3::new(0.08, 0.08, 0.15));
    let green = Material::new(Vec3::new(0.15, 0.45, 0.30)).rough(0.25).glow(0.5);
    scene.draw(scene.primitives.sphere, body * shape, green);
    let flap = (time * 70.0).sin() * 0.7;
    let wing = Material::new(Vec3::splat(0.5)).rough(0.3).translucent(0.6).glow(0.15);
    for side in [-1.0, 1.0] {
        let transform = body
            * Mat4::from_rotation_z(side * flap)
            * Mat4::from_translation(Vec3::new(side * 0.15, 0.04, 0.06))
            * Mat4::from_scale(Vec3::new(0.24, 0.006, 0.12));
        scene.draw(scene.primitives.cube, transform, wing);
    }
}

fn draw_projectiles(hunt: &Hunt, scene: &mut Scene) {
    let hot = Vec3::new(1.0, 0.25, 0.10);
    for bolt in &hunt.bolts {
        let tail = bolt.position - bolt.velocity * 0.04;
        let transform = segment_transform(tail, bolt.position, 0.05);
        let material = Material::new(hot).glow(12.0);
        scene.draw_in(Layer::Unshadowed, scene.primitives.cylinder, transform, material);
        scene.glows.push(GlowLight { position: bolt.position, color: hot * 2.0, range: 6.0 });
    }
    for web in &hunt.webs {
        let tail = web.position - web.velocity * (1.4 / WEB_SPEED);
        let thread = segment_transform(tail, web.position, 0.025);
        scene.draw_in(Layer::Unshadowed, scene.primitives.cylinder, thread, SILK);
        let blob = Mat4::from_translation(web.position) * Mat4::from_scale(Vec3::splat(0.14));
        scene.draw_in(Layer::Unshadowed, scene.primitives.sphere, blob, SILK);
    }
}

fn draw_vent(hunt: &Hunt, time: f32, scene: &mut Scene) {
    let bar = |scene: &mut Scene, offset: Vec3, size: Vec3, material: Material| {
        let transform = Mat4::from_translation(VENT + offset) * Mat4::from_scale(size);
        scene.draw_in(Layer::Unshadowed, scene.primitives.cube, transform, material);
    };
    for side in [-1.0, 1.0] {
        bar(scene, Vec3::new(side * 1.5, -0.06, 0.0), Vec3::new(0.25, 0.14, 3.25), DARK_METAL);
        bar(scene, Vec3::new(0.0, -0.06, side * 1.5), Vec3::new(3.25, 0.14, 0.25), DARK_METAL);
    }
    if !hunt.vent_is_open() {
        for i in -4..=4 {
            let offset = Vec3::new(i as f32 * 0.31, -0.04, 0.0);
            bar(scene, offset, Vec3::new(0.12, 0.08, 2.9), DARK_METAL);
        }
        return;
    }
    let green = Vec3::new(0.25, 1.0, 0.45);
    let pulse = 1.0 + 0.3 * (time * 3.0).sin();
    bar(scene, Vec3::ZERO, Vec3::new(2.8, 0.03, 2.8), Material::new(green).glow(2.0 * pulse));
    if scene.spots.len() < MAX_SPOTS {
        scene.spots.push(SpotLight {
            position: VENT - Vec3::Y * 0.1,
            direction: Vec3::NEG_Y,
            color: green * 4.0 * pulse,
            range: 26.0,
            inner_degrees: 14.0,
            outer_degrees: 26.0,
            radius: 0.6,
            haze: 0.04,
        });
    }
}
