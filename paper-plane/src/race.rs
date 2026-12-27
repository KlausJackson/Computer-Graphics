//! The race itself: planes, gates, stars, crashes and the ranking.

use engine::{
    glam::{Quat, Vec3},
    math::random_unit_vector,
    particles::{Particles, Style},
};

use crate::{
    course::{Course, Gate},
    flight::{Controls, Flight, CRUISE_SPEED, MAX_CHARGES},
    pilot::Pilot,
    room::{Room, UPDRAFTS},
};

pub const LAPS: usize = 3;
pub const PLAYER: usize = 0;
const COUNTDOWN_SECONDS: f32 = 3.5;
const PLANE_RADIUS: f32 = 0.45;
/// Hitting something faster than this (along its normal) ends in a crumple.
const CRASH_SPEED: f32 = 8.0;
const CRASH_SECONDS: f32 = 1.5;
const GATE_PUSH: f32 = 2.2;
/// A rival that finds no gate for this long starts again from the last one.
const LOST_SECONDS: f32 = 10.0;
const STAR_RADIUS: f32 = 2.0;
const STAR_SECONDS: f32 = 6.0;
const TRAIL_LENGTH: usize = 46;
const TRAIL_INTERVAL: f32 = 0.022;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Flying,
    Crumpled { left: f32, velocity: Vec3, spin: Vec3 },
}

pub struct Plane {
    pub name: &'static str,
    pub color: Vec3,
    pub flight: Flight,
    pub state: State,
    pub tumble: Quat,
    /// Recent positions, newest last.
    pub trail: Vec<Vec3>,
    pub gates_passed: usize,
    pub finish_time: Option<f32>,
    pub best_lap: Option<f32>,
    pub drafting: bool,
    lap_started: f32,
    last_gate_time: f32,
    /// Makes rivals slightly faster or slower than the player.
    pace: f32,
    pilot: Pilot,
}

pub struct Star {
    pub position: Vec3,
    /// Seconds until it is back after being collected.
    pub hidden: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    CountdownTick,
    Go,
    Gate,
    Lap,
    Finish,
    Star,
    Boost,
    Crash,
    Scrape,
}

pub struct Race {
    pub room: Room,
    pub course: Course,
    pub planes: Vec<Plane>,
    pub stars: Vec<Star>,
    pub particles: Particles,
    /// Negative during the countdown.
    pub time: f32,
    trail_clock: f32,
    rng: fastrand::Rng,
}

impl Race {
    pub fn new(seed: u64) -> Self {
        let course = Course::new();
        let start = course.gates[0];
        let grid = [
            ("You", Vec3::new(0.10, 0.90, 0.16), 1.0, Pilot::BOLD),
            ("Red", Vec3::new(0.95, 0.08, 0.06), 0.98, Pilot::BOLD),
            ("Yellow", Vec3::new(0.95, 0.78, 0.08), 0.93, Pilot::CAREFUL),
        ];
        let side = start.direction.cross(Vec3::Y).normalize();
        let planes = grid
            .into_iter()
            .enumerate()
            .map(|(i, (name, color, pace, pilot))| {
                let offset = side * (i as f32 - 1.0) * 2.4 - start.direction * 12.0;
                Plane::new(name, color, pace, pilot, Flight::new(start.position + offset, start.direction))
            })
            .collect();
        let stars =
            course.star_positions().into_iter().map(|position| Star { position, hidden: 0.0 }).collect();
        Self {
            room: Room::new(),
            course,
            planes,
            stars,
            particles: Particles::default(),
            time: -COUNTDOWN_SECONDS,
            trail_clock: 0.0,
            rng: fastrand::Rng::with_seed(seed),
        }
    }

    pub fn next_gate(&self, plane: &Plane) -> Gate {
        self.course.gates[plane.gates_passed % self.course.gates.len()]
    }

    /// Current lap of a plane, from 1 to [`LAPS`].
    pub fn lap(&self, plane: &Plane) -> usize {
        (plane.gates_passed.max(1) - 1) / self.course.gates.len() + 1
    }

    /// Indices of the planes, leader first.
    pub fn ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.planes.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.planes[a], &self.planes[b]);
            let finish = |plane: &Plane| plane.finish_time.unwrap_or(f32::INFINITY);
            finish(a).total_cmp(&finish(b)).then(self.progress(b).total_cmp(&self.progress(a)))
        });
        order
    }

    fn progress(&self, plane: &Plane) -> f32 {
        let gap = self.next_gate(plane).position.distance(plane.flight.position);
        plane.gates_passed as f32 + 1.0 - (gap / 100.0).min(1.0)
    }

    /// `player` is `None` when the computer flies all planes. Events concern the player only.
    pub fn update(&mut self, player: Option<Controls>, dt: f32) -> Vec<Event> {
        let mut events = Vec::new();
        self.room.update(dt);
        self.particles.update(dt);
        self.emit_warm_air(dt);
        let before = self.time;
        self.time += dt;
        if self.time < 0.0 {
            let ticked = before.ceil() != self.time.ceil() && self.time > -3.0;
            return if ticked { vec![Event::CountdownTick] } else { events };
        }
        if before < 0.0 {
            events.push(Event::Go);
        }
        for star in &mut self.stars {
            star.hidden -= dt;
        }
        for index in 0..self.planes.len() {
            let mut happened = Vec::new();
            self.update_plane(index, player.filter(|_| index == PLAYER), dt, &mut happened);
            if index == PLAYER {
                events.append(&mut happened);
            }
        }
        self.record_trails(dt);
        events
    }

    fn update_plane(&mut self, index: usize, player: Option<Controls>, dt: f32, events: &mut Vec<Event>) {
        if let State::Crumpled { .. } = self.planes[index].state {
            self.tumble(index, dt);
            return;
        }
        let factor = self.cruise_factor(index);
        let drafting = self.is_drafting(index);
        let plane = &mut self.planes[index];
        plane.drafting = drafting;
        let next = plane.gates_passed % self.course.gates.len();
        // Once past the finish line the computer takes over.
        let controls = match player {
            Some(controls) if plane.finish_time.is_none() => controls,
            _ => plane.pilot.controls(&plane.flight, &self.course, next, &self.room),
        };
        let start = plane.flight.position;
        let wind = self.room.wind_at(start);
        if plane.flight.update(&controls, wind, factor, dt) {
            events.push(Event::Boost);
        }
        let end = plane.flight.position;
        self.collide(index, events);
        self.collect_stars(index, events);
        if self.course.gates[next].is_crossed(start, end) {
            self.pass_gate(index, events);
        } else if player.is_none() && self.time - self.planes[index].last_gate_time > LOST_SECONDS {
            self.planes[index].last_gate_time = self.time;
            self.respawn(index);
        }
    }

    fn cruise_factor(&self, index: usize) -> f32 {
        let plane = &self.planes[index];
        let draft = if plane.drafting { 1.15 } else { 1.0 };
        if index == PLAYER {
            return draft;
        }
        // Rivals wait a little for a player who fell behind, and hurry after one who got away.
        let lead = self.progress(plane) - self.progress(&self.planes[PLAYER]);
        plane.pace * draft * (1.0 - lead * 0.03).clamp(0.80, 1.06)
    }

    /// Flying close behind another plane reduces drag.
    fn is_drafting(&self, index: usize) -> bool {
        let flight = &self.planes[index].flight;
        self.planes.iter().enumerate().any(|(i, other)| {
            let offset = other.flight.position - flight.position;
            i != index
                && other.state == State::Flying
                && (1.5..10.0).contains(&offset.length())
                && offset.normalize().dot(flight.direction()) > 0.95
        })
    }

    fn collide(&mut self, index: usize, events: &mut Vec<Event>) {
        let plane = &mut self.planes[index];
        let gap = self.room.distance(plane.flight.position);
        if gap > PLANE_RADIUS {
            return;
        }
        let normal = self.room.normal(plane.flight.position);
        let direction = plane.flight.direction();
        plane.flight.position += normal * (PLANE_RADIUS - gap);
        let impact = -direction.dot(normal) * plane.flight.speed;
        if impact > CRASH_SPEED {
            plane.crumple(normal, &mut self.rng);
            let scrap = Style {
                material: engine::gfx::Material::new(plane.color).translucent(0.5),
                size: Vec3::new(0.16, 0.01, 0.22),
                gravity: 3.0,
                drag: 1.8,
                lifetime: 1.6,
            };
            self.particles.burst(plane.flight.position, 26, 9.0, scrap);
            events.push(Event::Crash);
        } else if impact > 0.0 {
            // Glance off.
            plane.flight.point_along(direction - normal * direction.dot(normal) * 1.4);
            plane.flight.speed *= 0.88;
            events.push(Event::Scrape);
        }
    }

    fn collect_stars(&mut self, index: usize, events: &mut Vec<Event>) {
        let flight = &mut self.planes[index].flight;
        for star in self.stars.iter_mut().filter(|star| star.hidden <= 0.0) {
            if flight.charges < MAX_CHARGES && star.position.distance(flight.position) < STAR_RADIUS {
                star.hidden = STAR_SECONDS;
                flight.charges += 1;
                self.particles.burst(star.position, 18, 5.0, Style::spark(Vec3::new(1.0, 0.75, 0.2)));
                events.push(Event::Star);
            }
        }
    }

    fn pass_gate(&mut self, index: usize, events: &mut Vec<Event>) {
        let gates = self.course.gates.len();
        let plane = &mut self.planes[index];
        let through_start = plane.gates_passed.is_multiple_of(gates);
        plane.gates_passed += 1;
        plane.last_gate_time = self.time;
        plane.flight.speed += GATE_PUSH;
        if plane.finish_time.is_some() {
            return;
        }
        let laps_done = (plane.gates_passed - 1) / gates;
        if !through_start || laps_done == 0 {
            if through_start {
                plane.lap_started = self.time;
            }
            events.push(Event::Gate);
            return;
        }
        let lap = self.time - plane.lap_started;
        plane.best_lap = Some(plane.best_lap.map_or(lap, |best| best.min(lap)));
        plane.lap_started = self.time;
        if laps_done == LAPS {
            plane.finish_time = Some(self.time);
            events.push(Event::Finish);
        } else {
            events.push(Event::Lap);
        }
    }

    fn tumble(&mut self, index: usize, dt: f32) {
        let plane = &mut self.planes[index];
        let State::Crumpled { left, mut velocity, spin } = plane.state else { return };
        velocity += (Vec3::NEG_Y * 9.0 - velocity * 0.8) * dt;
        plane.flight.position += velocity * dt;
        plane.tumble = Quat::from_scaled_axis(spin * dt) * plane.tumble;
        let gap = self.room.distance(plane.flight.position);
        if gap < PLANE_RADIUS {
            let normal = self.room.normal(plane.flight.position);
            plane.flight.position += normal * (PLANE_RADIUS - gap);
            velocity -= normal * velocity.dot(normal).min(0.0) * 1.3;
        }
        plane.state = State::Crumpled { left: left - dt, velocity, spin };
        if left < dt {
            self.respawn(index);
        }
    }

    /// Puts a plane back into the last gate it passed.
    pub fn respawn(&mut self, index: usize) {
        let gates = &self.course.gates;
        let plane = &mut self.planes[index];
        let gate = gates[(plane.gates_passed + gates.len() - 1) % gates.len()];
        let charges = plane.flight.charges;
        // Just behind the ring, so that it is not crossed a second time.
        plane.flight = Flight::new(gate.position + gate.direction * 0.5, gate.direction);
        plane.flight.charges = charges;
        plane.flight.speed = CRUISE_SPEED * 0.8;
        plane.state = State::Flying;
        plane.trail.clear();
    }

    fn record_trails(&mut self, dt: f32) {
        self.trail_clock += dt;
        if self.trail_clock < TRAIL_INTERVAL {
            return;
        }
        self.trail_clock = 0.0;
        for plane in &mut self.planes {
            if plane.trail.len() == TRAIL_LENGTH {
                plane.trail.remove(0);
            }
            plane.trail.push(plane.flight.position);
        }
    }

    fn emit_warm_air(&mut self, dt: f32) {
        for updraft in UPDRAFTS {
            if self.rng.f32() > 45.0 * dt {
                continue;
            }
            let offset = random_unit_vector(&mut self.rng).with_y(0.0) * updraft.radius * 0.8;
            let style = Style {
                material: engine::gfx::Material::new(Vec3::new(1.0, 0.45, 0.15)).glow(0.9),
                size: Vec3::splat(0.07),
                gravity: -1.0,
                drag: 0.0,
                lifetime: 2.2,
            };
            self.particles.emit(updraft.base + offset, Vec3::Y * (5.0 + 3.0 * self.rng.f32()), style);
        }
    }
}

impl Plane {
    fn new(name: &'static str, color: Vec3, pace: f32, pilot: Pilot, flight: Flight) -> Self {
        Self {
            name,
            color,
            flight,
            state: State::Flying,
            tumble: Quat::IDENTITY,
            trail: Vec::new(),
            gates_passed: 0,
            finish_time: None,
            best_lap: None,
            drafting: false,
            lap_started: 0.0,
            last_gate_time: 0.0,
            pace,
            pilot,
        }
    }

    pub fn is_flying(&self) -> bool {
        self.state == State::Flying
    }

    fn crumple(&mut self, normal: Vec3, rng: &mut fastrand::Rng) {
        let direction = self.flight.direction();
        let bounce = direction - 2.0 * direction.dot(normal) * normal;
        self.tumble = self.flight.rotation();
        self.state = State::Crumpled {
            left: CRASH_SECONDS,
            velocity: bounce * self.flight.speed * 0.3 + normal * 2.0,
            spin: random_unit_vector(rng) * 9.0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn computer_pilots_finish_the_race() {
        // Different frame rates lead to different races.
        for steps_per_second in [60.0, 90.0, 144.0] {
            let mut race = Race::new(1);
            while race.time < 150.0 && race.planes.iter().any(|plane| plane.finish_time.is_none()) {
                race.update(None, 1.0 / steps_per_second);
            }
            for plane in &race.planes {
                let time = plane
                    .finish_time
                    .unwrap_or_else(|| panic!("{} stopped after {} gates", plane.name, plane.gates_passed));
                println!("{}: {time:.1} s, best lap {:.1} s", plane.name, plane.best_lap.unwrap());
                assert!(time > 30.0);
            }
        }
    }

    #[test]
    fn flying_into_a_wall_crumples_and_respawns() {
        let mut race = Race::new(1);
        race.time = 0.0;
        race.planes[PLAYER].flight = Flight::new(Vec3::new(38.0, 25.0, 30.0), Vec3::X);
        let mut crashed = false;
        for _ in 0..180 {
            crashed |= race.update(Some(Controls::default()), DT).contains(&Event::Crash);
        }
        assert!(crashed);
        let plane = &race.planes[PLAYER];
        assert!(plane.is_flying() || matches!(plane.state, State::Crumpled { .. }));
        assert!(race.room.distance(plane.flight.position) > 0.0);
    }

    #[test]
    fn nobody_moves_during_the_countdown() {
        let mut race = Race::new(1);
        let start = race.planes[PLAYER].flight.position;
        race.update(Some(Controls::default()), 1.0);
        assert_eq!(race.planes[PLAYER].flight.position, start);
    }

    #[test]
    fn passing_a_gate_takes_the_lead() {
        let mut race = Race::new(1);
        race.planes[2].gates_passed = 3;
        assert_eq!(race.ranking()[0], 2);
    }
}
