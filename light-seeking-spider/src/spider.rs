//! Spider movement on any surface, jumping and web-zipping.

use engine::{
    glam::{Quat, Vec2, Vec3},
    math::{damp, look_rotation, slerp_dir},
    sdf::{Hit, World},
};

use crate::legs::{Legs, Pose};

pub const BODY_HEIGHT: f32 = 0.5;
pub const MAX_HEALTH: f32 = 100.0;
pub const MAX_SILK: f32 = 100.0;
pub const ZIP_RANGE: f32 = 26.0;
pub const ZIP_COST: f32 = 18.0;
pub const WEB_COST: f32 = 22.0;

/// Inner corners are rounded with this radius, so walking into a wall becomes walking up it.
const CORNER_RADIUS: f32 = 1.6;
const WALK_SPEED: f32 = 5.0;
const SPRINT_SPEED: f32 = 8.0;
const ZIP_SPEED: f32 = 26.0;
const GRAVITY: f32 = 15.0;
const SILK_PER_SECOND: f32 = 7.0;

/// What the player (or the autopilot) wants this update.
#[derive(Clone, Copy, Default)]
pub struct Controls {
    /// Direction to walk in, in world space, at most unit length.
    pub walk: Vec3,
    pub sprint: bool,
    /// Direction to jump towards.
    pub jump: Option<Vec3>,
    /// Surface to zip to.
    pub zip: Option<Hit>,
    /// Direction to shoot a web in.
    pub web: Option<Vec3>,
}

#[derive(Clone, Copy)]
enum Motion {
    Crawling,
    Airborne { seconds: f32 },
    Zipping { anchor: Hit },
}

pub struct Spider {
    pub position: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub velocity: Vec3,
    pub health: f32,
    pub silk: f32,
    pub legs: Legs,
    motion: Motion,
}

/// Things worth a sound.
#[derive(Clone, Copy, Default)]
pub struct Moves {
    pub footsteps: usize,
    pub jumped: bool,
    pub zipped: bool,
    pub landed: bool,
}

impl Spider {
    pub fn new(position: Vec3) -> Self {
        let (up, forward) = (Vec3::Y, Vec3::NEG_Z);
        let pose = Pose { position, rotation: look_rotation(forward, up) };
        Self {
            position,
            up,
            forward,
            velocity: Vec3::ZERO,
            health: MAX_HEALTH,
            silk: MAX_SILK,
            legs: Legs::new(&pose, BODY_HEIGHT),
            motion: Motion::Crawling,
        }
    }

    pub fn pose(&self) -> Pose {
        Pose { position: self.position, rotation: look_rotation(self.forward, self.up) }
    }

    pub fn is_alive(&self) -> bool {
        self.health > 0.0
    }

    pub fn is_crawling(&self) -> bool {
        matches!(self.motion, Motion::Crawling)
    }

    /// End of the thread while zipping.
    pub fn zip_anchor(&self) -> Option<Vec3> {
        match self.motion {
            Motion::Zipping { anchor } => Some(anchor.point),
            _ => None,
        }
    }

    /// Distance at which the hunters hear the spider.
    pub fn noise_radius(&self) -> f32 {
        if self.is_crawling() && self.velocity.length() > WALK_SPEED * 1.2 {
            13.0
        } else {
            0.0
        }
    }

    pub fn update(&mut self, world: &World, controls: &Controls, dt: f32) -> Moves {
        let mut moves = Moves::default();
        self.silk = (self.silk + SILK_PER_SECOND * dt).min(MAX_SILK);
        if let Some(anchor) = controls.zip.filter(|_| self.silk >= ZIP_COST) {
            self.silk -= ZIP_COST;
            self.motion = Motion::Zipping { anchor };
            moves.zipped = true;
        }
        match self.motion {
            Motion::Crawling => {
                if let Some(direction) = controls.jump {
                    self.velocity = self.velocity * 0.6 + self.up * 5.5 + direction * 6.5;
                    self.motion = Motion::Airborne { seconds: 0.0 };
                    moves.jumped = true;
                } else {
                    self.crawl(world, controls, dt);
                    moves.footsteps = self.legs.walk(world, &self.pose(), self.velocity, dt);
                }
            }
            Motion::Airborne { seconds } => {
                self.velocity += Vec3::NEG_Y * GRAVITY * dt;
                self.motion = Motion::Airborne { seconds: seconds + dt };
                moves.landed = self.fly(world, seconds > 0.18, dt);
            }
            Motion::Zipping { anchor } => {
                let offset = anchor.point + anchor.normal * BODY_HEIGHT - self.position;
                self.velocity = offset.normalize_or(-anchor.normal) * ZIP_SPEED;
                let arrived = offset.length() < ZIP_SPEED * dt + BODY_HEIGHT;
                moves.landed = self.fly(world, arrived, dt) || arrived;
                if arrived {
                    self.land(anchor.normal);
                } else if world.distance(self.position) < 0.25 {
                    // Something is in the way: grab it instead.
                    self.land(world.normal(self.position));
                    moves.landed = true;
                }
            }
        }
        moves
    }

    fn crawl(&mut self, world: &World, controls: &Controls, dt: f32) {
        let speed = if controls.sprint { SPRINT_SPEED } else { WALK_SPEED };
        // Keep the wished speed when the wish points partly into the surface.
        let wish = controls.walk.reject_from_normalized(self.up).normalize_or_zero()
            * controls.walk.length().min(1.0)
            * speed;
        self.velocity = self.velocity.lerp(wish, damp(11.0, dt)).reject_from_normalized(self.up);
        self.position += self.velocity * dt;

        // Hover at a constant distance from the surface; its gradient is the new "up".
        let normal = world.smooth_normal(self.position, CORNER_RADIUS);
        let gap = world.smooth_distance(self.position, CORNER_RADIUS);
        self.position += normal * (BODY_HEIGHT - gap) * damp(18.0, dt);
        self.keep_outside(world, BODY_HEIGHT * 0.6);
        self.turn_up_towards(normal, damp(12.0, dt));

        if wish.length() > 0.5 {
            let heading = wish.reject_from_normalized(self.up).normalize_or(self.forward);
            self.forward = slerp_dir(self.forward, heading, damp(9.0, dt));
        }
        let level = self.forward.reject_from_normalized(self.up);
        self.forward = level.try_normalize().unwrap_or_else(|| self.up.any_orthonormal_vector());
    }

    /// Moves through the air; returns true on landing.
    fn fly(&mut self, world: &World, may_land: bool, dt: f32) -> bool {
        self.position += self.velocity * dt;
        let gap = world.distance(self.position);
        let normal = world.normal(self.position);
        if gap < 2.5 {
            self.turn_up_towards(normal, damp(9.0, dt));
        }
        self.legs.tuck(&self.pose(), damp(14.0, dt));
        self.keep_outside(world, 0.15);
        if may_land && gap < BODY_HEIGHT {
            self.land(normal);
            return true;
        }
        false
    }

    fn land(&mut self, normal: Vec3) {
        self.motion = Motion::Crawling;
        self.velocity = self.velocity.reject_from_normalized(normal) * 0.4;
    }

    fn keep_outside(&mut self, world: &World, clearance: f32) {
        let gap = world.distance(self.position);
        if gap < clearance {
            self.position += world.normal(self.position) * (clearance - gap);
        }
    }

    /// Tilts the whole body, so that "forward" stays forward across an edge.
    fn turn_up_towards(&mut self, normal: Vec3, blend: f32) {
        let new_up = slerp_dir(self.up, normal, blend);
        let tilt = Quat::from_rotation_arc(self.up, new_up);
        self.forward = (tilt * self.forward).normalize();
        self.velocity = if self.is_crawling() { tilt * self.velocity } else { self.velocity };
        self.up = new_up;
    }
}

/// Turns a 2D stick direction into a world direction on the plane the camera considers level.
pub fn walk_direction(stick: Vec2, heading: Vec3, up: Vec3) -> Vec3 {
    (heading * stick.y + heading.cross(up) * stick.x).clamp_length_max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn walks_from_the_floor_up_a_wall_and_onto_the_ceiling() {
        let world = World::new(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 8.0, 10.0));
        let mut spider = Spider::new(Vec3::new(0.0, BODY_HEIGHT, 0.0));
        let mut seen_wall = false;
        for _ in 0..(8.0 / DT) as usize {
            let controls = Controls { walk: spider.forward, ..Default::default() };
            spider.update(&world, &controls, DT);
            seen_wall |= spider.up.z > 0.95;
            let gap = world.distance(spider.position);
            assert!((0.2..1.3).contains(&gap), "left the surface: {gap}");
            if spider.up.y < -0.95 {
                assert!(seen_wall);
                return;
            }
        }
        panic!("never reached the ceiling, up = {}", spider.up);
    }

    #[test]
    fn stays_on_surfaces_when_wandering_through_the_room() {
        let world = room::build(3).world;
        let mut rng = fastrand::Rng::with_seed(5);
        let mut spider = Spider::new(room::SPIDER_START);
        let mut walk = Vec3::ZERO;
        for i in 0..6000 {
            if i % 90 == 0 {
                walk = engine::math::random_unit_vector(&mut rng);
            }
            let controls = Controls { walk, sprint: i % 200 < 100, ..Default::default() };
            spider.update(&world, &controls, DT);
            let gap = world.distance(spider.position);
            assert!(spider.position.is_finite() && (0.05..1.5).contains(&gap), "step {i}: gap {gap}");
            for joints in spider.legs.joints(&spider.pose()) {
                assert!(
                    joints.windows(2).all(|bone| bone[0].distance(bone[1]) < 1.0),
                    "step {i}: {joints:?}"
                );
            }
        }
    }

    #[test]
    fn jumping_off_the_ceiling_lands_on_the_floor() {
        let world = World::new(Vec3::splat(-10.0), Vec3::splat(10.0));
        let mut spider = Spider::new(Vec3::Y * (10.0 - BODY_HEIGHT));
        spider.up = Vec3::NEG_Y;
        let jump = Controls { jump: Some(Vec3::NEG_Y), ..Default::default() };
        assert!(spider.update(&world, &jump, DT).jumped);
        for _ in 0..240 {
            spider.update(&world, &Controls::default(), DT);
        }
        assert!(spider.is_crawling() && spider.position.y < -9.0 && spider.up.y > 0.95);
    }

    #[test]
    fn zipping_reaches_the_anchor() {
        let world = World::new(Vec3::splat(-10.0), Vec3::splat(10.0));
        let mut spider = Spider::new(Vec3::new(0.0, BODY_HEIGHT - 10.0, 0.0));
        let anchor = world.raycast(spider.position, Vec3::new(0.0, 1.0, 1.0).normalize(), 40.0);
        spider.update(&world, &Controls { zip: anchor, ..Default::default() }, DT);
        for _ in 0..120 {
            spider.update(&world, &Controls::default(), DT);
        }
        assert!(spider.is_crawling() && spider.position.distance(anchor.unwrap().point) < 1.5);
    }
}
