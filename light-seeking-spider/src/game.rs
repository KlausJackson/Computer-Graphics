//! Rules of the game, split in two: [`Hunt`] simulates one level,
//! [`SpiderGame`] handles screens, input and sound around it.

use engine::{
    audio::{Audio, LoopId, SoundId, Tone, Wave},
    gfx::{Camera, Renderer, Scene, MAX_SPOTS},
    glam::{Vec2, Vec3},
    hud::Hud,
    input::Input,
    level::Level,
    math::damp,
    particles::{Particles, Style},
    Context, Game, KeyCode, MouseButton, Options,
};

use crate::{
    autopilot::Autopilot,
    bots::{self, Bot, Kind, Quarry, Surroundings},
    camera::FollowCamera,
    combat::{Bolt, Impact, Web, WEB_SPEED},
    hud,
    lamps::{self, Lamp},
    nav::Nav,
    prey::{self, Fly},
    render::Models,
    room,
    spider::{walk_direction, Controls, Spider, MAX_HEALTH, MAX_SILK, WEB_COST, ZIP_COST, ZIP_RANGE},
};

const POUNCE_RANGE: f32 = 1.7;
const VENT_RANGE: f32 = 2.0;
const MAX_HUNTERS_AT_START: u32 = 4;
const MAX_SKILL: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Running,
    Escaped,
    Killed,
}

/// Everything the outside world may want to react to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Footstep,
    Jump,
    Land,
    Zip,
    WebShot,
    WebHit,
    BoltFired,
    Hurt,
    Spotted,
    BotDestroyed,
    FlyEaten,
    LampDrained,
    VentOpened,
}

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub seconds: f32,
    pub destroyed: u32,
    pub times_spotted: u32,
}

/// One level from start to escape or death.
pub struct Hunt {
    pub level_number: u32,
    pub level: Level,
    pub spider: Spider,
    pub lamps: [Lamp; lamps::COUNT],
    pub bots: Vec<Bot>,
    pub flies: Vec<Fly>,
    pub bolts: Vec<Bolt>,
    pub webs: Vec<Web>,
    pub particles: Particles,
    pub camera: FollowCamera,
    /// How brightly lit the spider is, from 0 to 1.
    pub exposure: f32,
    /// The lamp being drained right now.
    pub feeding: Option<usize>,
    /// Fades from 1 to 0 after a hit.
    pub pain: f32,
    pub stats: Stats,
    pub outcome: Outcome,
    navs: (Nav, Nav),
    rng: fastrand::Rng,
}

impl Hunt {
    pub fn new(level_number: u32, seed: u64) -> Self {
        let mut rng = fastrand::Rng::with_seed(seed);
        let level = room::build(rng.u64(..));
        let lamps = lamps::all();
        let spider = Spider::new(room::SPIDER_START);
        let mut hunt = Self {
            level_number,
            navs: bots::build_navs(&level.world),
            flies: (0..prey::COUNT).map(|_| Fly::new(&level.world, &lamps, &mut rng)).collect(),
            camera: FollowCamera::new(spider.position, spider.forward),
            spider,
            lamps,
            level,
            bots: Vec::new(),
            bolts: Vec::new(),
            webs: Vec::new(),
            particles: Particles::default(),
            exposure: 0.0,
            feeding: None,
            pain: 0.0,
            stats: Stats::default(),
            outcome: Outcome::Running,
            rng,
        };
        for _ in 0..(level_number + 1).min(MAX_HUNTERS_AT_START) {
            hunt.spawn_bot();
        }
        hunt
    }

    pub fn lamps_left(&self) -> usize {
        self.lamps.iter().filter(|lamp| lamp.is_lit()).count()
    }

    pub fn vent_is_open(&self) -> bool {
        self.lamps_left() == 0
    }

    pub fn update(&mut self, controls: &Controls, dt: f32) -> Vec<Event> {
        let mut events = Vec::new();
        self.stats.seconds += dt;
        self.pain *= 1.0 - damp(3.0, dt);
        self.particles.update(dt);
        if self.outcome != Outcome::Killed {
            self.update_spider(controls, dt, &mut events);
            self.feed(dt, &mut events);
        }
        self.update_exposure(dt);
        self.update_bots(dt, &mut events);
        self.update_projectiles(dt, &mut events);
        self.pounce(&mut events);
        if self.vent_is_open() && self.spider.position.distance(room::VENT) < VENT_RANGE {
            self.outcome = Outcome::Escaped;
        }
        events
    }

    fn update_spider(&mut self, controls: &Controls, dt: f32, events: &mut Vec<Event>) {
        let moves = self.spider.update(&self.level.world, controls, dt);
        for (happened, event) in [
            (moves.jumped, Event::Jump),
            (moves.zipped, Event::Zip),
            (moves.landed, Event::Land),
            (moves.footsteps > 0, Event::Footstep),
        ] {
            if happened {
                events.push(event);
            }
        }
        if let Some(direction) = controls.web.filter(|_| self.spider.silk >= WEB_COST) {
            self.spider.silk -= WEB_COST;
            self.webs.push(Web {
                position: self.spider.position + self.spider.up * 0.3,
                velocity: direction * WEB_SPEED,
            });
            events.push(Event::WebShot);
        }
        for fly in &mut self.flies {
            if fly.update(&self.level.world, &self.lamps, self.spider.position, &mut self.rng, dt) {
                self.spider.health = (self.spider.health + 15.0).min(MAX_HEALTH);
                self.spider.silk = (self.spider.silk + 35.0).min(MAX_SILK);
                events.push(Event::FlyEaten);
            }
        }
    }

    fn feed(&mut self, dt: f32, events: &mut Vec<Event>) {
        let position = self.spider.position;
        let within_reach =
            |lamp: &Lamp| lamp.is_lit() && lamp.position.distance(position) < lamps::FEEDING_RANGE;
        self.feeding = self.lamps.iter().position(within_reach);
        let Some(index) = self.feeding else { return };

        let lamp = &mut self.lamps[index];
        if self.rng.f32() < 40.0 * dt {
            // Light streams from the lamp into the spider.
            let style = Style { gravity: 0.0, drag: 0.0, lifetime: 0.5, ..Style::spark(lamp.color) };
            self.particles.emit(lamp.position, (position - lamp.position) * 2.0, style);
        }
        if !lamp.drain(dt) {
            return;
        }
        self.particles.burst(lamp.position, 40, 6.0, Style::spark(lamp.color));
        self.spider.health = (self.spider.health + 20.0).min(MAX_HEALTH);
        events.push(if self.vent_is_open() { Event::VentOpened } else { Event::LampDrained });
        // The hunters notice the lamp going out, and reinforcements arrive.
        for bot in &mut self.bots {
            bot.alert(position);
        }
        self.spawn_bot();
    }

    fn spawn_bot(&mut self) {
        // Lamps and torches share the available shadow maps.
        if self.bots.len() + self.lamps_left() >= MAX_SPOTS {
            return;
        }
        let kind = if self.bots.len() % 3 == 1 { Kind::Rover } else { Kind::Drone };
        let skill = (1.0 + 0.1 * (self.level_number - 1) as f32).min(MAX_SKILL);
        let (flying, driving) = &self.navs;
        let around = Surroundings { world: &self.level.world, flying, driving };
        self.bots.push(Bot::spawn(kind, skill, &around, self.spider.position, &mut self.rng));
    }

    fn update_exposure(&mut self, dt: f32) {
        let point = self.spider.position + self.spider.up * 0.3;
        let world = &self.level.world;
        let from_lamps: f32 = self.lamps.iter().map(|lamp| lamp.exposure_at(point, world)).sum();
        let in_torchlight = self.bots.iter().any(|bot| bot.sees(point, world));
        let exposure = (from_lamps * 0.9 + if in_torchlight { 0.6 } else { 0.0 }).min(1.0);
        self.exposure += (exposure - self.exposure) * damp(8.0, dt);
    }

    fn update_bots(&mut self, dt: f32, events: &mut Vec<Event>) {
        let quarry = Quarry {
            position: self.spider.position,
            velocity: self.spider.velocity,
            exposure: self.exposure,
            noise_radius: self.spider.noise_radius().max(if self.feeding.is_some() {
                lamps::FEEDING_NOISE
            } else {
                0.0
            }),
        };
        let quarry = Some(&quarry).filter(|_| self.outcome == Outcome::Running);
        let (flying, driving) = &self.navs;
        let around = Surroundings { world: &self.level.world, flying, driving };
        let mut alarm = false;
        for bot in &mut self.bots {
            let actions = bot.update(quarry, &around, &mut self.rng, dt);
            if let Some(bolt) = actions.bolt {
                self.bolts.push(bolt);
                events.push(Event::BoltFired);
            }
            alarm |= actions.spotted;
        }
        if alarm {
            self.stats.times_spotted += 1;
            events.push(Event::Spotted);
            for bot in &mut self.bots {
                bot.alert(self.spider.position);
            }
        }
    }

    fn update_projectiles(&mut self, dt: f32, events: &mut Vec<Event>) {
        let world = &self.level.world;
        let bolt_spark = Style::spark(Vec3::new(1.0, 0.35, 0.15));
        let silk = Style { gravity: 3.0, ..Style::spark(Vec3::splat(0.25)) };

        let mut damage = 0.0;
        self.bolts.retain_mut(|bolt| match bolt.update(world, self.spider.position, 0.6, dt) {
            Impact::None => true,
            Impact::Wall(point) => {
                self.particles.burst(point, 8, 4.0, bolt_spark);
                false
            }
            Impact::Target(_) => {
                self.particles.burst(bolt.position, 14, 4.0, bolt_spark);
                damage += bolt.damage;
                false
            }
        });
        let bots = &mut self.bots;
        self.webs.retain_mut(|web| {
            let targets = bots.iter().map(|bot| bot.position);
            match web.update(world, targets, bots::RADIUS + 0.35, dt) {
                Impact::None => true,
                Impact::Wall(point) => {
                    self.particles.burst(point, 10, 2.0, silk);
                    false
                }
                Impact::Target(index) => {
                    bots[index].wrap_in_web();
                    self.particles.burst(web.position, 20, 3.0, silk);
                    events.push(Event::WebHit);
                    false
                }
            }
        });
        if damage > 0.0 && self.outcome == Outcome::Running {
            self.hurt(damage, events);
        }
    }

    fn hurt(&mut self, damage: f32, events: &mut Vec<Event>) {
        self.spider.health = (self.spider.health - damage).max(0.0);
        self.pain = 1.0;
        self.camera.shake(0.7);
        events.push(Event::Hurt);
        if !self.spider.is_alive() {
            self.outcome = Outcome::Killed;
        }
    }

    /// Touching a webbed hunter takes it apart.
    fn pounce(&mut self, events: &mut Vec<Event>) {
        if self.outcome != Outcome::Running {
            return;
        }
        let position = self.spider.position;
        let before = self.bots.len();
        self.bots.retain(|bot| {
            let destroyed = bot.is_webbed() && bot.position.distance(position) < POUNCE_RANGE;
            if destroyed {
                self.particles.burst(bot.position, 60, 8.0, Style::spark(Vec3::new(1.0, 0.6, 0.2)));
            }
            !destroyed
        });
        let destroyed = before - self.bots.len();
        if destroyed > 0 {
            self.stats.destroyed += destroyed as u32;
            self.camera.shake(0.5);
            events.push(Event::BotDestroyed);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Title,
    Playing,
    Paused,
    /// The level has ended one way or the other.
    Over,
}

struct Sounds {
    events: Vec<(Event, SoundId, f32)>,
    hum: LoopId,
}

pub struct SpiderGame {
    screen: Screen,
    hunt: Hunt,
    models: Models,
    sounds: Sounds,
    autopilot: Autopilot,
    autoplay: bool,
    time: f32,
    quit: bool,
}

impl SpiderGame {
    fn start_level(&mut self, number: u32) {
        self.hunt = Hunt::new(number, fastrand::u64(..));
        self.autopilot = Autopilot::default();
        self.screen = Screen::Playing;
    }

    fn handle_screen_keys(&mut self, input: &Input) {
        let confirm = input.pressed(KeyCode::Enter)
            || input.pressed(KeyCode::Space)
            || input.mouse_pressed(MouseButton::Left);
        match self.screen {
            Screen::Title if confirm => self.start_level(1),
            Screen::Title if input.pressed(KeyCode::Escape) => self.quit = true,
            Screen::Playing if input.pressed(KeyCode::Escape) || input.focus_lost() => {
                self.screen = Screen::Paused;
            }
            Screen::Paused if confirm || input.pressed(KeyCode::Escape) => self.screen = Screen::Playing,
            Screen::Paused if input.pressed(KeyCode::KeyR) => self.start_level(self.hunt.level_number),
            Screen::Paused if input.pressed(KeyCode::KeyQ) => self.quit = true,
            Screen::Over if input.pressed(KeyCode::Escape) => self.quit = true,
            Screen::Over if input.pressed(KeyCode::Enter) || self.autoplay => {
                let escaped = self.hunt.outcome == Outcome::Escaped;
                self.start_level(self.hunt.level_number + escaped as u32);
            }
            _ => {}
        }
    }

    fn player_controls(&self, input: &Input) -> Controls {
        use KeyCode::*;
        let camera = &self.hunt.camera;
        let world = &self.hunt.level.world;
        let stick = Vec2::new(
            input.axis(&[KeyA, ArrowLeft], &[KeyD, ArrowRight]),
            input.axis(&[KeyS, ArrowDown], &[KeyW, ArrowUp]),
        );
        let aim_direction = || {
            let start = self.hunt.spider.position;
            let target = camera.aim(world, 60.0).map(|hit| hit.point);
            target.map_or(camera.look(), |point| (point - start).normalize_or(camera.look()))
        };
        Controls {
            walk: walk_direction(stick, camera.heading(), camera.up()),
            sprint: input.held(ShiftLeft),
            jump: input.pressed(Space).then(|| camera.look()),
            zip: input.mouse_pressed(MouseButton::Right).then(|| camera.aim(world, ZIP_RANGE)).flatten(),
            web: input.mouse_pressed(MouseButton::Left).then(aim_direction),
        }
    }

    fn play_events(&self, events: &[Event], audio: &Audio) {
        for event in events {
            if let Some((_, sound, volume)) = self.sounds.events.iter().find(|(e, ..)| e == event) {
                audio.play(*sound, *volume);
            }
        }
    }

    fn update_hum(&self, audio: &Audio) {
        let position = self.hunt.spider.position;
        let nearest =
            self.hunt.bots.iter().map(|bot| bot.position.distance(position)).fold(f32::INFINITY, f32::min);
        let volume = if self.screen == Screen::Playing { 0.9 / (1.0 + nearest * 0.35) } else { 0.0 };
        audio.set_loop(self.sounds.hum, volume, 0.8);
    }
}

impl Game for SpiderGame {
    const TITLE: &'static str = "Light Seeking Spider";

    fn new(gfx: &mut Renderer, audio: &mut Audio, options: &Options) -> Self {
        Self {
            screen: if options.autoplay { Screen::Playing } else { Screen::Title },
            hunt: Hunt::new(1, 7),
            models: Models::new(gfx),
            sounds: Sounds::new(audio),
            autopilot: Autopilot::default(),
            autoplay: options.autoplay,
            time: 0.0,
            quit: false,
        }
    }

    fn update(&mut self, context: &Context, dt: f32) {
        self.handle_screen_keys(context.input);
        self.update_hum(context.audio);
        if self.screen == Screen::Paused {
            return;
        }
        self.time += dt;

        let hunt = &mut self.hunt;
        let automatic = self.autoplay || self.screen == Screen::Title;
        let (controls, mouse) = if automatic {
            let world = &hunt.level.world;
            hunt.camera.drift_behind(hunt.spider.forward, dt);
            let controls = self.autopilot.controls(&hunt.spider, &hunt.lamps, &hunt.bots, world, dt);
            (controls, Vec2::ZERO)
        } else if self.screen == Screen::Playing {
            (self.player_controls(context.input), context.input.mouse_delta())
        } else {
            (Controls::default(), Vec2::ZERO)
        };

        let hunt = &mut self.hunt;
        let events = hunt.update(&controls, dt);
        hunt.camera.update(&hunt.level.world, hunt.spider.position, hunt.spider.up, mouse, dt);
        if self.screen == Screen::Title {
            if self.hunt.outcome != Outcome::Running {
                self.hunt = Hunt::new(1, fastrand::u64(..));
            }
            return;
        }
        self.play_events(&events, context.audio);
        if self.screen == Screen::Playing && self.hunt.outcome != Outcome::Running {
            self.screen = Screen::Over;
        }
    }

    fn draw(&self, scene: &mut Scene) {
        scene.camera = self.view();
        self.models.draw(&self.hunt, self.time, scene);
    }

    fn hud(&self, hud: &Hud) {
        hud::draw(hud, &self.hunt, self.screen, &self.view());
    }

    fn captures_mouse(&self) -> bool {
        self.screen == Screen::Playing && !self.autoplay
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }
}

impl SpiderGame {
    fn view(&self) -> Camera {
        self.hunt.camera.view(self.time)
    }
}

/// Whether the crosshair is on something the spider can zip to.
pub fn can_zip(hunt: &Hunt) -> bool {
    hunt.spider.silk >= ZIP_COST && hunt.camera.aim(&hunt.level.world, ZIP_RANGE).is_some()
}

impl Sounds {
    fn new(audio: &mut Audio) -> Self {
        use Wave::*;
        let tone = |wave, from_hz, to_hz, seconds| Tone { wave, from_hz, to_hz, seconds };
        let table: [(Event, f32, &[Tone]); 13] = [
            (Event::Footstep, 0.05, &[tone(Noise, 5000.0, 2500.0, 0.025)]),
            (Event::Jump, 0.20, &[tone(Noise, 900.0, 3500.0, 0.18)]),
            (Event::Land, 0.25, &[tone(Noise, 1200.0, 300.0, 0.12)]),
            (Event::Zip, 0.25, &[tone(Sine, 300.0, 1500.0, 0.22)]),
            (Event::WebShot, 0.30, &[tone(Noise, 7000.0, 1500.0, 0.14)]),
            (Event::WebHit, 0.35, &[tone(Sine, 700.0, 180.0, 0.25)]),
            (Event::BoltFired, 0.18, &[tone(Square, 1300.0, 260.0, 0.13)]),
            (Event::Hurt, 0.45, &[tone(Noise, 700.0, 150.0, 0.30)]),
            (Event::Spotted, 0.30, &[tone(Square, 660.0, 660.0, 0.10), tone(Square, 990.0, 990.0, 0.22)]),
            (Event::BotDestroyed, 0.55, &[tone(Noise, 3000.0, 80.0, 0.7)]),
            (Event::FlyEaten, 0.30, &[tone(Sine, 520.0, 780.0, 0.07), tone(Sine, 780.0, 1040.0, 0.12)]),
            (Event::LampDrained, 0.40, &[tone(Sine, 880.0, 110.0, 0.8)]),
            (
                Event::VentOpened,
                0.40,
                &[
                    tone(Sine, 440.0, 440.0, 0.14),
                    tone(Sine, 554.0, 554.0, 0.14),
                    tone(Sine, 659.0, 659.0, 0.5),
                ],
            ),
        ];
        Self {
            events: table.map(|(event, volume, tones)| (event, audio.sound(tones), volume)).into(),
            hum: audio.noise_loop(0.03),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn autoplay(hunt: &mut Hunt, seconds: f32, immortal: bool) {
        let mut autopilot = Autopilot::default();
        for _ in 0..(seconds / DT) as usize {
            if immortal {
                hunt.spider.health = MAX_HEALTH;
            }
            let controls = autopilot.controls(&hunt.spider, &hunt.lamps, &hunt.bots, &hunt.level.world, DT);
            hunt.update(&controls, DT);
            if hunt.outcome != Outcome::Running {
                return;
            }
        }
    }

    #[test]
    fn the_level_can_be_completed() {
        for seed in [1, 2, 3] {
            let mut hunt = Hunt::new(1, seed);
            autoplay(&mut hunt, 180.0, true);
            assert_eq!(hunt.outcome, Outcome::Escaped, "seed {seed}: {} lamps left", hunt.lamps_left());
        }
    }

    #[test]
    fn standing_still_in_the_open_is_deadly() {
        let mut hunt = Hunt::new(4, 1);
        for _ in 0..(180.0 / DT) as usize {
            hunt.update(&Controls::default(), DT);
        }
        assert_eq!(hunt.outcome, Outcome::Killed);
    }

    #[test]
    fn hunters_and_lamps_never_exceed_the_shadow_maps() {
        let mut hunt = Hunt::new(9, 1);
        for index in 0..lamps::COUNT {
            hunt.lamps[index].energy = 0.0;
            hunt.spawn_bot();
            hunt.spawn_bot();
            assert!(hunt.bots.len() + hunt.lamps_left() <= MAX_SPOTS);
        }
    }

    #[test]
    fn webbed_hunters_can_be_destroyed() {
        let mut hunt = Hunt::new(1, 1);
        let count = hunt.bots.len();
        hunt.bots[0].wrap_in_web();
        hunt.bots[0].position = hunt.spider.position + Vec3::X;
        let events = hunt.update(&Controls::default(), DT);
        assert!(events.contains(&Event::BotDestroyed));
        assert_eq!(hunt.bots.len(), count - 1);
    }
}
