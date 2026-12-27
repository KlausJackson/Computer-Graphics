//! Screens, input and sound around a [`Race`].

use engine::{
    audio::{Audio, LoopId, SoundId, Tone, Wave},
    gfx::{Renderer, Scene},
    hud::Hud,
    input::Input,
    Context, Game, KeyCode, Options,
};

use crate::{
    camera::ChaseCamera,
    flight::{Controls, MAX_SPEED},
    hud,
    race::{Event, Race, PLAYER},
    render::Models,
};

/// How long the finished race stays in view before the results appear.
const RESULTS_DELAY: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Title,
    Racing,
    Paused,
    Results,
}

struct Sounds {
    events: Vec<(Event, SoundId, f32)>,
    wind: LoopId,
}

pub struct PlaneGame {
    screen: Screen,
    race: Race,
    camera: ChaseCamera,
    models: Models,
    sounds: Sounds,
    autoplay: bool,
    invert_pitch: bool,
    time: f32,
    quit: bool,
}

impl PlaneGame {
    fn start_race(&mut self) {
        self.race = Race::new(fastrand::u64(..));
        self.camera = ChaseCamera::new(&self.race.planes[PLAYER].flight);
        self.screen = Screen::Racing;
    }

    fn handle_keys(&mut self, input: &Input) {
        let confirm = input.pressed(KeyCode::Enter);
        let escape = input.pressed(KeyCode::Escape);
        if input.pressed(KeyCode::KeyI) {
            self.invert_pitch = !self.invert_pitch;
        }
        match self.screen {
            Screen::Title | Screen::Results if confirm => self.start_race(),
            Screen::Title | Screen::Results if escape => self.quit = true,
            Screen::Racing if escape || input.focus_lost() => self.screen = Screen::Paused,
            Screen::Racing if input.pressed(KeyCode::KeyR) && self.race.time > 0.0 => {
                self.race.respawn(PLAYER);
            }
            Screen::Paused if confirm || escape => self.screen = Screen::Racing,
            Screen::Paused if input.pressed(KeyCode::KeyN) => self.start_race(),
            Screen::Paused if input.pressed(KeyCode::KeyQ) => self.quit = true,
            _ => {}
        }
    }

    fn player_controls(&self, input: &Input) -> Controls {
        use KeyCode::*;
        let climb = input.axis(&[KeyS, ArrowDown], &[KeyW, ArrowUp]);
        Controls {
            turn: input.axis(&[KeyA, ArrowLeft], &[KeyD, ArrowRight]),
            pitch: if self.invert_pitch { -climb } else { climb },
            boost: input.pressed(Space),
            brake: input.held(ShiftLeft),
        }
    }

    fn update_wind(&self, audio: &Audio) {
        let speed = self.race.planes[PLAYER].flight.speed / MAX_SPEED;
        let volume = if self.screen == Screen::Racing { 0.1 + 0.9 * speed * speed } else { 0.0 };
        audio.set_loop(self.sounds.wind, volume, 0.6 + speed);
    }
}

impl Game for PlaneGame {
    const TITLE: &'static str = "Paper Plane";

    fn new(gfx: &mut Renderer, audio: &mut Audio, options: &Options) -> Self {
        let race = Race::new(1);
        Self {
            screen: if options.autoplay { Screen::Racing } else { Screen::Title },
            camera: ChaseCamera::new(&race.planes[PLAYER].flight),
            race,
            models: Models::new(gfx),
            sounds: Sounds::new(audio),
            autoplay: options.autoplay,
            invert_pitch: false,
            time: 0.0,
            quit: false,
        }
    }

    fn update(&mut self, context: &Context, dt: f32) {
        self.handle_keys(context.input);
        self.update_wind(context.audio);
        if self.screen == Screen::Paused {
            return;
        }
        self.time += dt;

        let by_hand = self.screen == Screen::Racing && !self.autoplay;
        let controls = by_hand.then(|| self.player_controls(context.input));
        let events = self.race.update(controls, dt);

        let player = &self.race.planes[PLAYER];
        let finished = player.finish_time;
        if self.screen == Screen::Racing && finished.is_none() {
            self.camera.follow(&player.flight, &self.race.room, dt);
        } else {
            self.camera.orbit(&player.flight, &self.race.room, self.time, dt);
        }
        if self.screen != Screen::Racing {
            return;
        }
        for event in &events {
            if let Some((_, sound, volume)) = self.sounds.events.iter().find(|(e, ..)| e == event) {
                context.audio.play(*sound, *volume);
            }
        }
        if finished.is_some_and(|time| self.race.time > time + RESULTS_DELAY) {
            self.screen = Screen::Results;
        }
    }

    fn draw(&self, scene: &mut Scene) {
        scene.camera = self.camera.view();
        self.models.draw(&self.race, PLAYER, self.time, scene);
    }

    fn hud(&self, hud: &Hud) {
        hud::draw(hud, &self.race, self.screen, &self.camera.view());
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }
}

impl Sounds {
    fn new(audio: &mut Audio) -> Self {
        use Wave::*;
        let tone = |wave, from_hz, to_hz, seconds| Tone { wave, from_hz, to_hz, seconds };
        let table: [(Event, f32, &[Tone]); 9] = [
            (Event::CountdownTick, 0.30, &[tone(Sine, 440.0, 440.0, 0.18)]),
            (Event::Go, 0.35, &[tone(Sine, 880.0, 880.0, 0.5)]),
            (Event::Gate, 0.22, &[tone(Sine, 660.0, 990.0, 0.16)]),
            (Event::Lap, 0.30, &[tone(Sine, 660.0, 660.0, 0.1), tone(Sine, 990.0, 990.0, 0.25)]),
            (
                Event::Finish,
                0.35,
                &[
                    tone(Sine, 523.0, 523.0, 0.14),
                    tone(Sine, 659.0, 659.0, 0.14),
                    tone(Sine, 784.0, 784.0, 0.6),
                ],
            ),
            (Event::Star, 0.25, &[tone(Sine, 1200.0, 1200.0, 0.06), tone(Sine, 1600.0, 1600.0, 0.15)]),
            (Event::Boost, 0.40, &[tone(Noise, 900.0, 5000.0, 0.5)]),
            (Event::Crash, 0.50, &[tone(Noise, 6000.0, 700.0, 0.4)]),
            (Event::Scrape, 0.12, &[tone(Noise, 4000.0, 2000.0, 0.07)]),
        ];
        Self {
            events: table.map(|(event, volume, tones)| (event, audio.sound(tones), volume)).into(),
            wind: audio.noise_loop(0.08),
        }
    }
}
