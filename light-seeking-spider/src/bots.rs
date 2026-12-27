//! The hunters: flying drones and floor rovers that look for the spider with torches.

use engine::{
    gfx::SpotLight,
    glam::Vec3,
    math::{damp, random_unit_vector, slerp_dir},
    sdf::World,
};

use crate::{combat::Bolt, nav::Nav};

const VISION_RANGE: f32 = 25.0;
const VISION_DEGREES: f32 = 27.0;
/// Closer than this the spider is noticed from any side.
const TOUCH_RANGE: f32 = 2.2;
/// How long a hunter keeps chasing without seeing its prey.
const MEMORY_SECONDS: f32 = 2.5;
const SEARCH_SECONDS: f32 = 9.0;
pub const WEBBED_SECONDS: f32 = 7.0;
pub const RADIUS: f32 = 0.75;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Drone,
    Rover,
}

/// What distinguishes the two kinds.
struct Traits {
    patrol_speed: f32,
    chase_speed: f32,
    preferred_distance: f32,
    reload_seconds: f32,
    bolt_speed: f32,
    bolt_damage: f32,
}

impl Kind {
    fn traits(self) -> Traits {
        match self {
            Kind::Drone => Traits {
                patrol_speed: 3.2,
                chase_speed: 6.8,
                preferred_distance: 7.0,
                reload_seconds: 1.1,
                bolt_speed: 19.0,
                bolt_damage: 13.0,
            },
            Kind::Rover => Traits {
                patrol_speed: 2.8,
                chase_speed: 7.6,
                preferred_distance: 5.0,
                reload_seconds: 0.45,
                bolt_speed: 15.0,
                bolt_damage: 7.0,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Patrol,
    /// Going to where the spider was last seen or heard.
    Search {
        left: f32,
    },
    Chase {
        unseen: f32,
    },
    /// Wrapped in silk and harmless.
    Webbed {
        left: f32,
    },
}

/// What the hunters can perceive of the spider.
#[derive(Clone, Copy)]
pub struct Quarry {
    pub position: Vec3,
    pub velocity: Vec3,
    /// How brightly lit it is, from 0 to 1.
    pub exposure: f32,
    pub noise_radius: f32,
}

/// The room as the hunters know it.
pub struct Surroundings<'a> {
    pub world: &'a World,
    pub flying: &'a Nav,
    pub driving: &'a Nav,
}

#[derive(Default)]
pub struct Actions {
    pub bolt: Option<Bolt>,
    pub spotted: bool,
}

pub struct Bot {
    pub kind: Kind,
    pub position: Vec3,
    pub velocity: Vec3,
    /// Where the torch points.
    pub gaze: Vec3,
    pub mode: Mode,
    /// Fills up while the spider is in view; at 1 the chase begins.
    pub suspicion: f32,
    last_seen: Vec3,
    path: Vec<Vec3>,
    path_age: f32,
    reload: f32,
    clock: f32,
    /// Multiplies speed and rate of fire; 1 on the first level.
    skill: f32,
}

impl Bot {
    pub fn spawn(
        kind: Kind,
        skill: f32,
        around: &Surroundings,
        away_from: Vec3,
        rng: &mut fastrand::Rng,
    ) -> Self {
        let nav = nav_for(kind, around);
        // Of a few candidates take the one farthest from the player.
        let position = (0..8)
            .map(|_| nav.random_point(rng))
            .max_by(|a, b| a.distance(away_from).total_cmp(&b.distance(away_from)))
            .expect("eight candidates");
        Self {
            kind,
            position,
            velocity: Vec3::ZERO,
            // Facing away gives the player a moment before the first search beam.
            gaze: (position - away_from).with_y(-2.0).normalize_or(Vec3::NEG_Y),
            mode: Mode::Patrol,
            suspicion: 0.0,
            last_seen: position,
            path: Vec::new(),
            path_age: 0.0,
            reload: 1.0,
            clock: rng.f32() * 10.0,
            skill,
        }
    }

    pub fn is_webbed(&self) -> bool {
        matches!(self.mode, Mode::Webbed { .. })
    }

    pub fn is_chasing(&self) -> bool {
        matches!(self.mode, Mode::Chase { .. })
    }

    pub fn wrap_in_web(&mut self) {
        self.mode = Mode::Webbed { left: WEBBED_SECONDS };
        self.suspicion = 0.0;
        self.path.clear();
    }

    /// Another hunter or a noise gave the spider away.
    pub fn alert(&mut self, position: Vec3) {
        if matches!(self.mode, Mode::Patrol | Mode::Search { .. }) {
            self.last_seen = position;
            self.mode = Mode::Search { left: SEARCH_SECONDS };
            self.path.clear();
        }
    }

    pub fn torch(&self) -> SpotLight {
        let color = match self.mode {
            Mode::Patrol => Vec3::new(0.75, 0.9, 1.0),
            Mode::Search { .. } => Vec3::new(1.0, 0.72, 0.25),
            Mode::Chase { .. } => Vec3::new(1.0, 0.18, 0.12),
            Mode::Webbed { .. } => Vec3::ZERO,
        };
        SpotLight {
            position: self.position + self.gaze * 0.75,
            direction: self.gaze,
            color: color * 7.0,
            range: VISION_RANGE + 5.0,
            inner_degrees: VISION_DEGREES * 0.6,
            outer_degrees: VISION_DEGREES,
            radius: 0.08,
            haze: 0.016,
        }
    }

    pub fn sees(&self, point: Vec3, world: &World) -> bool {
        if self.is_webbed() {
            return false;
        }
        let offset = point - self.position;
        let distance = offset.length();
        let in_cone = self.gaze.angle_between(offset) < VISION_DEGREES.to_radians();
        (distance < TOUCH_RANGE || (in_cone && distance < VISION_RANGE))
            && world.line_of_sight(self.position, point)
    }

    /// `quarry` is `None` once the spider is dead or gone.
    pub fn update(
        &mut self,
        quarry: Option<&Quarry>,
        around: &Surroundings,
        rng: &mut fastrand::Rng,
        dt: f32,
    ) -> Actions {
        self.clock += dt;
        if let Mode::Webbed { left } = self.mode {
            self.struggle(left - dt, around.world, dt);
            return Actions::default();
        }
        let visible = quarry.filter(|q| self.sees(q.position, around.world));
        let spotted = self.think(quarry, visible, dt);
        self.steer(visible, around, rng, dt);
        self.look(visible, dt);
        let bolt = visible.and_then(|q| self.shoot(q, rng, dt));
        Actions { bolt, spotted }
    }

    fn struggle(&mut self, left: f32, world: &World, dt: f32) {
        self.velocity.y -= 14.0 * dt;
        self.position += self.velocity * dt;
        self.stay_clear(world, RADIUS);
        self.velocity *= 1.0 - damp(1.5, dt);
        self.mode = if left > 0.0 { Mode::Webbed { left } } else { Mode::Search { left: SEARCH_SECONDS } };
        self.last_seen = self.position;
    }

    /// Updates the mode; returns true when the spider has just been spotted.
    fn think(&mut self, quarry: Option<&Quarry>, visible: Option<&Quarry>, dt: f32) -> bool {
        if let Some(q) = visible {
            let distance = q.position.distance(self.position);
            let closeness = 1.25 - distance / VISION_RANGE;
            self.suspicion += (0.5 + 1.8 * q.exposure) * closeness * dt * 1.5;
            self.last_seen = q.position;
        } else {
            self.suspicion -= 0.3 * dt;
        }
        self.suspicion = self.suspicion.clamp(0.0, 1.0);

        let heard = quarry.filter(|q| q.position.distance(self.position) < q.noise_radius);
        match self.mode {
            Mode::Chase { unseen } => {
                let unseen = if visible.is_some() { 0.0 } else { unseen + dt };
                self.mode = if unseen > MEMORY_SECONDS {
                    Mode::Search { left: SEARCH_SECONDS }
                } else {
                    Mode::Chase { unseen }
                };
            }
            _ if self.suspicion >= 1.0 => {
                self.mode = Mode::Chase { unseen: 0.0 };
                self.reload = 0.5;
                self.path.clear();
                return true;
            }
            Mode::Search { left } => {
                self.mode = if left < dt { Mode::Patrol } else { Mode::Search { left: left - dt } };
            }
            _ => {
                if let Some(q) = heard {
                    self.alert(q.position);
                } else if self.suspicion > 0.4 {
                    self.alert(self.last_seen);
                }
            }
        }
        false
    }

    fn steer(&mut self, visible: Option<&Quarry>, around: &Surroundings, rng: &mut fastrand::Rng, dt: f32) {
        let traits = self.kind.traits();
        let speed = if self.is_chasing() { traits.chase_speed * self.skill } else { traits.patrol_speed };
        let close = visible.is_some_and(|q| q.position.distance(self.position) < traits.preferred_distance);

        let wish = if self.is_chasing() && close {
            // Circle around the spider instead of running into it.
            self.path.clear();
            let side = (self.last_seen - self.position).cross(Vec3::Y).normalize_or_zero();
            side * (self.clock * 0.9).sin().signum() * speed * 0.6
        } else {
            self.follow_path(around, rng, dt) * speed
        };
        self.velocity = self.velocity.lerp(wish, damp(4.0, dt));
        self.position += self.velocity * dt;
        match self.kind {
            Kind::Drone => self.stay_clear(around.world, 1.0),
            Kind::Rover => {
                self.position.y = RADIUS;
                self.velocity.y = 0.0;
                self.stay_clear(around.world, RADIUS);
            }
        }
    }

    /// Direction to the next waypoint; plans a new path when needed.
    fn follow_path(&mut self, around: &Surroundings, rng: &mut fastrand::Rng, dt: f32) -> Vec3 {
        let nav = nav_for(self.kind, around);
        self.path_age += dt;
        let outdated = self.is_chasing() && self.path_age > 0.6;
        if self.path.is_empty() || outdated || self.path_age > 15.0 {
            let goal = match self.mode {
                Mode::Patrol => nav.random_point(rng),
                Mode::Chase { .. } => self.last_seen,
                _ => self.last_seen + random_unit_vector(rng) * 4.0,
            };
            self.path = nav.path(self.position, goal);
            self.path.reverse(); // the next waypoint is popped from the end
            self.path_age = 0.0;
        }
        let flat = |v: Vec3| if self.kind == Kind::Rover { v.with_y(0.0) } else { v };
        while let Some(&next) = self.path.last() {
            let offset = flat(next - self.position);
            // Skip waypoints that were reached or that a later one makes redundant.
            let shortcut = self
                .path
                .iter()
                .rev()
                .nth(1)
                .is_some_and(|&after| flat(after - self.position).length() < flat(after - next).length());
            if offset.length() > 0.7 && !shortcut {
                return offset.normalize();
            }
            self.path.pop();
        }
        Vec3::ZERO
    }

    fn look(&mut self, visible: Option<&Quarry>, dt: f32) {
        let (target, rate) = if self.is_chasing() || visible.is_some() {
            (self.last_seen - self.position, 7.0)
        } else {
            // Sweep left and right, and up and down, around the direction of travel.
            let ahead = self.velocity.with_y(0.0).normalize_or(self.gaze.with_y(0.0));
            let side = ahead.cross(Vec3::Y);
            let sweep = side * (self.clock * 0.8).sin() * 0.9;
            let tilt = match self.kind {
                Kind::Drone => -0.35 + 0.55 * (self.clock * 0.47).sin(),
                Kind::Rover => 0.35 + 0.45 * (self.clock * 0.47).sin(),
            };
            (ahead + sweep + Vec3::Y * tilt, 2.5)
        };
        self.gaze = slerp_dir(self.gaze, target.normalize_or(self.gaze), damp(rate, dt));
    }

    fn shoot(&mut self, quarry: &Quarry, rng: &mut fastrand::Rng, dt: f32) -> Option<Bolt> {
        self.reload -= dt;
        let traits = self.kind.traits();
        if !self.is_chasing() || self.reload > 0.0 {
            return None;
        }
        self.reload = traits.reload_seconds / self.skill * (0.8 + 0.4 * rng.f32());
        // Lead the target, but not perfectly: a moving spider is hard to hit.
        let flight_time = quarry.position.distance(self.position) / traits.bolt_speed;
        let aim = quarry.position + quarry.velocity * flight_time * (0.5 + 0.7 * rng.f32());
        let direction = (aim - self.position).normalize_or(self.gaze) + random_unit_vector(rng) * 0.04;
        Some(Bolt {
            position: self.position + self.gaze * 0.9,
            velocity: direction.normalize() * traits.bolt_speed,
            damage: traits.bolt_damage,
        })
    }

    fn stay_clear(&mut self, world: &World, clearance: f32) {
        let gap = world.distance(self.position);
        if gap < clearance {
            let normal = world.normal(self.position);
            self.position += normal * (clearance - gap);
            self.velocity -= normal * self.velocity.dot(normal).min(0.0);
        }
    }
}

fn nav_for<'a>(kind: Kind, around: &Surroundings<'a>) -> &'a Nav {
    match kind {
        Kind::Drone => around.flying,
        Kind::Rover => around.driving,
    }
}

/// Grids for both kinds of hunters.
pub fn build_navs(world: &World) -> (Nav, Nav) {
    (Nav::flying(world, 1.05), Nav::driving(world, 1.3, 1.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room;

    const DT: f32 = 1.0 / 60.0;

    struct Fixture {
        world: World,
        flying: Nav,
        driving: Nav,
    }

    impl Fixture {
        fn new() -> Self {
            let world = room::build(1).world;
            let (flying, driving) = build_navs(&world);
            Self { world, flying, driving }
        }

        fn around(&self) -> Surroundings<'_> {
            Surroundings { world: &self.world, flying: &self.flying, driving: &self.driving }
        }
    }

    fn quarry(position: Vec3) -> Quarry {
        Quarry { position, velocity: Vec3::ZERO, exposure: 1.0, noise_radius: 0.0 }
    }

    #[test]
    fn hunters_patrol_without_leaving_the_room() {
        let fixture = Fixture::new();
        let mut rng = fastrand::Rng::with_seed(1);
        for kind in [Kind::Drone, Kind::Rover] {
            let mut bot = Bot::spawn(kind, 1.0, &fixture.around(), Vec3::ZERO, &mut rng);
            let mut travelled = 0.0;
            for _ in 0..3600 {
                let before = bot.position;
                bot.update(None, &fixture.around(), &mut rng, DT);
                travelled += before.distance(bot.position);
                assert!(fixture.world.distance(bot.position) > 0.4, "{kind:?} at {}", bot.position);
            }
            assert!(travelled > 60.0, "{kind:?} only moved {travelled}");
        }
    }

    #[test]
    fn a_visible_spider_is_chased_and_shot_at() {
        let fixture = Fixture::new();
        let mut rng = fastrand::Rng::with_seed(1);
        let mut bot = Bot::spawn(Kind::Drone, 1.0, &fixture.around(), Vec3::ZERO, &mut rng);
        bot.position = Vec3::new(2.0, 4.0, 8.0);
        bot.gaze = Vec3::new(0.0, -0.5, 1.0).normalize();
        let quarry = quarry(Vec3::new(2.0, 0.5, 15.0));
        let mut bolts = 0;
        for _ in 0..240 {
            bolts += bot.update(Some(&quarry), &fixture.around(), &mut rng, DT).bolt.is_some() as usize;
        }
        assert!(bot.is_chasing() && bolts >= 2, "{:?}, {bolts} bolts", bot.mode);
    }

    #[test]
    fn webbed_hunters_are_blind_until_they_break_free() {
        let fixture = Fixture::new();
        let mut rng = fastrand::Rng::with_seed(1);
        let mut bot = Bot::spawn(Kind::Drone, 1.0, &fixture.around(), Vec3::ZERO, &mut rng);
        bot.wrap_in_web();
        let quarry = quarry(bot.position + bot.gaze);
        assert!(!bot.sees(quarry.position, &fixture.world));
        for _ in 0..((WEBBED_SECONDS + 0.5) / DT) as usize {
            bot.update(None, &fixture.around(), &mut rng, DT);
        }
        assert!(!bot.is_webbed());
    }
}
