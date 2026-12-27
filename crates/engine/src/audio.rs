//! Sound effects synthesised at start-up, so that the games ship without audio files.

use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink, Source};

const SAMPLE_RATE: u32 = 44_100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Square,
    Noise,
}

/// A decaying tone that glides from one frequency to another.
#[derive(Clone, Copy)]
pub struct Tone {
    pub wave: Wave,
    pub from_hz: f32,
    pub to_hz: f32,
    pub seconds: f32,
}

#[derive(Clone, Copy)]
pub struct SoundId(usize);

/// A looping sound whose volume follows the game.
#[derive(Clone, Copy)]
pub struct LoopId(usize);

#[derive(Default)]
pub struct Audio {
    output: Option<(OutputStream, OutputStreamHandle)>,
    sounds: Vec<Vec<f32>>,
    loops: Vec<Option<Sink>>,
}

impl Audio {
    /// Opens the default device. A missing device only means silence.
    pub fn open() -> Self {
        Self { output: OutputStream::try_default().ok(), ..Self::default() }
    }

    /// Accepts every call and stays quiet; for tests and screenshots.
    pub fn muted() -> Self {
        Self::default()
    }

    /// Registers a sound made of `tones` played one after another.
    pub fn sound(&mut self, tones: &[Tone]) -> SoundId {
        self.sounds.push(tones.iter().flat_map(|&tone| synthesise(tone)).collect());
        SoundId(self.sounds.len() - 1)
    }

    pub fn play(&self, SoundId(index): SoundId, volume: f32) {
        if let Some((_, handle)) = &self.output {
            let source = SamplesBuffer::new(1, SAMPLE_RATE, self.sounds[index].clone());
            // A sound that cannot start is not worth interrupting the game for.
            let _ = handle.play_raw(source.amplify(volume));
        }
    }

    /// Starts a silent loop of low-pass filtered noise; larger `brightness` (0..1) hisses more.
    pub fn noise_loop(&mut self, brightness: f32) -> LoopId {
        let sink = self.output.as_ref().and_then(|(_, handle)| Sink::try_new(handle).ok());
        if let Some(sink) = &sink {
            sink.set_volume(0.0);
            let samples = filtered_noise(3.0, brightness);
            sink.append(SamplesBuffer::new(1, SAMPLE_RATE, samples).repeat_infinite());
        }
        self.loops.push(sink);
        LoopId(self.loops.len() - 1)
    }

    pub fn set_loop(&self, LoopId(index): LoopId, volume: f32, speed: f32) {
        if let Some(sink) = &self.loops[index] {
            sink.set_volume(volume);
            sink.set_speed(speed);
        }
    }
}

fn synthesise(tone: Tone) -> Vec<f32> {
    let count = (tone.seconds * SAMPLE_RATE as f32) as usize;
    let mut rng = fastrand::Rng::with_seed(7);
    let mut phase = 0.0f32;
    let mut held_noise = 0.0;
    (0..count)
        .map(|i| {
            let t = i as f32 / count as f32;
            phase += (tone.from_hz + (tone.to_hz - tone.from_hz) * t) / SAMPLE_RATE as f32;
            let wrapped = phase >= 1.0;
            phase = phase.fract();
            let sample = match tone.wave {
                Wave::Sine => (phase * std::f32::consts::TAU).sin(),
                Wave::Square => 0.4 * if phase < 0.5 { 1.0 } else { -1.0 },
                Wave::Noise => {
                    if wrapped {
                        held_noise = rng.f32() * 2.0 - 1.0;
                    }
                    held_noise
                }
            };
            let attack = (i as f32 / 200.0).min(1.0);
            sample * attack * (1.0 - t).powi(2)
        })
        .collect()
}

fn filtered_noise(seconds: f32, brightness: f32) -> Vec<f32> {
    let count = (seconds * SAMPLE_RATE as f32) as usize;
    let fade = count / 8;
    let mut rng = fastrand::Rng::with_seed(11);
    let mut state = 0.0;
    let raw: Vec<f32> = (0..count + fade)
        .map(|_| {
            state += (rng.f32() * 2.0 - 1.0 - state) * brightness;
            state
        })
        .collect();
    // Cross-fade the tail into the head so that the loop has no click.
    (0..count)
        .map(|i| {
            let t = (i as f32 / fade as f32).min(1.0);
            let tail = if i < fade { raw[count + i] } else { 0.0 };
            raw[i] * t + tail * (1.0 - t)
        })
        .collect()
}
