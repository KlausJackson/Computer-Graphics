//! Procedural walking: every foot stays planted until the body has moved too far away,
//! then steps to where it is needed next. Joints are solved with inverse kinematics.

use std::f32::consts::PI;

use engine::{
    glam::{Quat, Vec3},
    sdf::World,
};

pub const COUNT: usize = 8;
pub const FEMUR: f32 = 0.78;
pub const TIBIA: f32 = 0.86;
pub const TARSUS: f32 = 0.66;

const STEP_TRIGGER: f32 = 0.42;
/// A foot this far off steps even if it is not its turn.
const STEP_EMERGENCY: f32 = 1.1;
const STEP_HEIGHT: f32 = 0.38;

/// Position and orientation of the body (-Z is forward).
#[derive(Clone, Copy)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
}

impl Pose {
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.position + self.rotation * local
    }

    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }
}

#[derive(Clone, Copy)]
struct Leg {
    hip: Vec3,
    /// Where the foot wants to be, relative to the body.
    rest: Vec3,
    foot: Vec3,
    step: Option<Step>,
}

#[derive(Clone, Copy)]
struct Step {
    from: Vec3,
    progress: f32,
}

#[derive(Clone)]
pub struct Legs {
    legs: [Leg; COUNT],
}

impl Legs {
    pub fn new(pose: &Pose, body_height: f32) -> Self {
        // Angle from straight ahead and reach of each pair, front to back.
        const PAIRS: [(f32, f32); 4] = [(30.0, 1.65), (66.0, 1.4), (108.0, 1.4), (150.0, 1.75)];
        let legs = std::array::from_fn(|i| {
            let (degrees, reach) = PAIRS[i / 2];
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let (sin, cos) = degrees.to_radians().sin_cos();
            let hip = Vec3::new(side * 0.20, -0.02, -0.26 + 0.15 * (i / 2) as f32);
            let rest = Vec3::new(side * sin * reach, -body_height, -cos * reach - 0.05);
            Leg { hip, rest, foot: pose.point(rest), step: None }
        });
        Self { legs }
    }

    /// Returns how many feet touched down.
    pub fn walk(&mut self, world: &World, pose: &Pose, velocity: Vec3, dt: f32) -> usize {
        let speed = velocity.length();
        let duration = (0.2 / (1.0 + speed * 0.12)).max(0.07);
        // Two alternating groups of four, as real spiders walk.
        let group = |i: usize| (i / 2 + i % 2) % 2;
        let mut stepping = [false; 2];
        for (i, leg) in self.legs.iter().enumerate() {
            stepping[group(i)] |= leg.step.is_some();
        }

        let mut landed = 0;
        for (i, leg) in self.legs.iter_mut().enumerate() {
            // Aim ahead so that the foot is in the right place when it lands.
            let target = foothold(world, pose, pose.point(leg.rest) + velocity * (duration + 0.05));
            if let Some(step) = &mut leg.step {
                step.progress += dt / duration;
                let t = step.progress.min(1.0);
                let lift = pose.up() * (t * PI).sin() * STEP_HEIGHT;
                leg.foot = step.from.lerp(target, t) + lift;
                if step.progress >= 1.0 {
                    leg.step = None;
                    landed += 1;
                }
                continue;
            }
            let error = leg.foot.distance(target);
            let own_turn = !stepping[1 - group(i)];
            if error > STEP_EMERGENCY || (own_turn && error > STEP_TRIGGER) {
                leg.step = Some(Step { from: leg.foot, progress: 0.0 });
                stepping[group(i)] = true;
            }
        }
        landed
    }

    /// Pulls the legs towards the body while jumping.
    pub fn tuck(&mut self, pose: &Pose, blend: f32) {
        for leg in &mut self.legs {
            leg.step = None;
            let tucked = pose.point(leg.rest * Vec3::new(0.8, 1.3, 0.8));
            leg.foot = leg.foot.lerp(tucked, blend);
        }
    }

    /// Hip, knee, ankle and foot of every leg.
    pub fn joints<'a>(&'a self, pose: &'a Pose) -> impl Iterator<Item = [Vec3; 4]> + 'a {
        self.legs.iter().map(|leg| solve(pose.point(leg.hip), leg.foot, pose.up()))
    }
}

/// Where a foot that would like to be at `ideal` can stand. Over an edge it just hangs in the air.
fn foothold(world: &World, pose: &Pose, ideal: Vec3) -> Vec3 {
    const MAX_DETOUR: f32 = 1.2;
    let up = pose.up();
    let below = world.raycast(ideal + up * 0.9, -up, 2.2).map(|hit| hit.point);
    below
        .into_iter()
        .chain([world.project_to_surface(ideal)])
        .find(|point| point.distance(ideal) < MAX_DETOUR)
        .unwrap_or(ideal)
}

/// Bends the leg upwards: the tarsus stands on the foot, two bones connect it to the hip.
fn solve(hip: Vec3, foot: Vec3, up: Vec3) -> [Vec3; 4] {
    let inward = (hip - foot).reject_from_normalized(up).normalize_or_zero();
    let ankle = foot + (up * 0.85 + inward * 0.35).normalize() * TARSUS;

    let reach = FEMUR + TIBIA;
    let offset = (ankle - hip).clamp_length(0.15, reach * 0.995);
    let ankle = hip + offset;
    // A foot out of reach is lifted rather than stretching the leg.
    let foot = ankle + (foot - ankle).clamp_length_max(TARSUS * 1.1);
    let distance = offset.length();
    let axis = offset / distance;
    // Law of cosines: where along the hip-ankle line the knee sits, and how far above it.
    let along = (FEMUR * FEMUR - TIBIA * TIBIA + distance * distance) / (2.0 * distance);
    let above = (FEMUR * FEMUR - along * along).max(0.0).sqrt();
    let pole = up.reject_from_normalized(axis).normalize_or(up);
    [hip, hip + axis * along + pole * above, ankle, foot]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bones_keep_their_length() {
        for foot in [Vec3::new(1.5, -0.5, 0.0), Vec3::new(0.9, 0.4, -0.8), Vec3::new(1.1, -0.9, 0.7)] {
            let [hip, knee, ankle, foot] = solve(Vec3::ZERO, foot, Vec3::Y);
            assert!((hip.distance(knee) - FEMUR).abs() < 1e-3);
            assert!((knee.distance(ankle) - TIBIA).abs() < 1e-3);
            assert!((ankle.distance(foot) - TARSUS).abs() < 1e-2);
            assert!(knee.y > ankle.y.min(hip.y), "knees point up");
        }
    }

    #[test]
    fn feet_follow_the_body() {
        let world = World::new(Vec3::new(-50.0, 0.0, -50.0), Vec3::new(50.0, 20.0, 50.0));
        let mut pose = Pose { position: Vec3::Y * 0.5, rotation: Quat::IDENTITY };
        let mut legs = Legs::new(&pose, 0.5);
        let velocity = Vec3::NEG_Z * 5.0;
        for _ in 0..200 {
            pose.position += velocity / 60.0;
            legs.walk(&world, &pose, velocity, 1.0 / 60.0);
        }
        for leg in &legs.legs {
            assert!(leg.foot.distance(pose.point(leg.rest)) < 1.5);
            assert!(leg.foot.y > -0.02 && leg.foot.y < STEP_HEIGHT + 0.05);
        }
    }
}
