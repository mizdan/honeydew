//! The bassist's left hand over the five strings (Noteahead's `ElectricBassDevice`): each note goes to the lowest fret
//! that reaches it on a free string, and a repeated one to its own string. A note that overlaps a held one within a
//! hand's reach is hammered on or pulled off instead of plucked, and letting go of it pulls off to the note still held
//! under it. Letting go of a string's last note mutes it.

use std::f64::consts::TAU;

use crate::filters::{CENTRE, Cut, DcBlocker, Tone};
use crate::string::{BassString, CHUNK, SURVEY, StringSettings, Stroke};

pub const STRINGS: usize = 5;
/// B0 E1 A1 D2 G2.
pub const OPEN: [u8; STRINGS] = [23, 28, 33, 38, 43];
const MAX_FRET: i32 = 24;
/// How far the hand reaches for a hammer-on or a pull-off, semitones.
const REACH: i32 = 5;
/// Notes this close together are a chord, each on its own string, s. (Ours: Noteahead hammers them on.)
const CHORD_S: f64 = 0.02;
/// The open strings' inharmonicity; a shorter string's grows with the square of how much shorter it is.
const INHARMONICITY: [f64; STRINGS] = [3.0e-4, 2.6e-4, 2.2e-4, 1.8e-4, 1.4e-4];
/// How fast a full pluck's spectrum falls, and how much faster the softest one's.
const HARD_TILT: f64 = 0.44;
const SOFT_TILT: f64 = 1.2;
const OUTPUT: f64 = 0.07;
/// The pitch follows the wheel, and the vibrato the mod wheel, in about these times, s.
const BEND_S: f64 = 0.005;
const VIBRATO_S: f64 = 0.05;
const VIBRATO_HZ: f64 = 5.0;
/// Up only: a fretted string can't be pushed flat.
const VIBRATO_CENTS: f64 = 40.0;
/// Below this (−140 dBFS) for [`REST_S`] with no string sounding, the engine rests.
const SILENCE: f32 = 1e-7;
const REST_S: f64 = 0.25;
const MIN_RATE: f32 = 16_000.0;
/// The keys one string remembers as held.
const HELD: usize = 16;

/// What the knobs give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub string: StringSettings,
    /// 0 rolled off ..= 1 open.
    pub tone: f64,
    /// How much a key's velocity counts, 0..=1.
    pub velocity: f32,
    /// Overlapping notes are hammered on and pulled off, not plucked.
    pub legato: bool,
    /// The cuts' places from 20 Hz (0) to 20 kHz (1).
    pub low_cut: f64,
    pub high_cut: f64,
    /// Semitones.
    pub bend_range: f64,
    pub gain: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            string: StringSettings::default(),
            tone: 0.9,
            velocity: 0.7,
            legato: true,
            low_cut: 0.0,
            high_cut: 1.0,
            bend_range: 2.0,
            gain: 1.0,
        }
    }
}

struct Voice {
    string: BassString,
    /// The keys held on the string, the sounding one last.
    held: [u8; HELD],
    holds: usize,
    /// The key sounding, held or ringing on.
    key: Option<u8>,
    velocity: f32,
    /// Samples since its last stroke.
    age: u32,
    /// The note's own bend (a slide), and where it is going.
    tuning: f64,
    tuning_to: f64,
}

impl Voice {
    fn held(&self) -> &[u8] {
        &self.held[..self.holds]
    }

    fn hold(&mut self, key: u8) {
        if self.holds == HELD {
            self.held.copy_within(1.., 0);
            self.holds -= 1;
        }
        self.held[self.holds] = key;
        self.holds += 1;
    }

    fn reset(&mut self) {
        self.string.reset();
        (self.key, self.holds) = (None, 0);
        (self.tuning, self.tuning_to) = (1.0, 1.0);
    }
}

/// An electric bass. Everything it needs is allocated in [`Self::new`]; every other method is real-time safe.
pub struct Engine {
    fs: f64,
    voices: [Voice; STRINGS],
    settings: Settings,
    tone: Tone,
    low_cut: Cut,
    high_cut: Cut,
    dc: DcBlocker,
    /// The pitch wheel, −1..=1.
    wheel: f64,
    bend: f64,
    bend_to: f64,
    vibrato: f64,
    vibrato_to: f64,
    vibrato_phase: f64,
    vibrato_ratio: f64,
    /// Samples into the current [`SURVEY`].
    at: usize,
    silent: u32,
}

impl Engine {
    pub fn new(sample_rate: f32) -> Self {
        let fs = f64::from(sample_rate.max(MIN_RATE));
        let mut engine = Self {
            fs,
            voices: std::array::from_fn(|_| Voice {
                string: BassString::new(fs),
                held: [0; HELD],
                holds: 0,
                key: None,
                velocity: 0.0,
                age: 0,
                tuning: 1.0,
                tuning_to: 1.0,
            }),
            settings: Settings::default(),
            tone: Tone::default(),
            low_cut: Cut::low(),
            high_cut: Cut::high(),
            dc: DcBlocker::new(fs),
            wheel: 0.0,
            bend: 1.0,
            bend_to: 1.0,
            vibrato: 0.0,
            vibrato_to: 0.0,
            vibrato_phase: 0.0,
            vibrato_ratio: 1.0,
            at: 0,
            silent: u32::MAX,
        };
        engine.set(&Settings::default());
        engine
    }

    pub fn set(&mut self, settings: &Settings) {
        self.settings = *settings;
        for v in &mut self.voices {
            v.string.set(&settings.string);
        }
        self.tone.set(settings.tone, self.fs);
        self.low_cut.set(settings.low_cut, self.fs);
        self.high_cut.set(settings.high_cut, self.fs);
        self.set_pitch_bend(self.wheel);
    }

    /// Silences it. The wheels stay where they are.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::reset);
        self.tone.reset();
        self.low_cut.reset();
        self.high_cut.reset();
        self.dc.reset();
        self.bend = self.bend_to;
        self.vibrato = self.vibrato_to;
        (self.vibrato_phase, self.vibrato_ratio) = (0.0, 1.0);
        (self.at, self.silent) = (0, u32::MAX);
    }

    /// `wheel` −1..=1, over the bend range.
    pub fn set_pitch_bend(&mut self, wheel: f64) {
        self.wheel = wheel;
        self.bend_to = (wheel * self.settings.bend_range / 12.0).exp2();
        if self.rests() {
            self.bend = self.bend_to;
        }
    }

    /// Finger vibrato, 0..=1.
    pub fn set_mod_wheel(&mut self, amount: f64) {
        self.vibrato_to = amount.clamp(0.0, 1.0);
    }

    /// Bends the sounding `key` alone by `semitones` from its own pitch.
    pub fn tune(&mut self, key: u8, semitones: f64) {
        for v in self.voices.iter_mut().filter(|v| v.key == Some(key)) {
            v.tuning_to = (semitones / 12.0).exp2();
        }
    }

    pub fn note_on(&mut self, key: u8, velocity: f32) {
        self.silent = 0;
        let counts = self.settings.velocity;
        let velocity = 1.0 - counts + counts * velocity.clamp(0.0, 1.0);
        let chord = (CHORD_S * self.fs) as u32;
        if self.settings.legato {
            for i in 0..STRINGS {
                let v = &self.voices[i];
                let Some(&under) = v.held().last() else {
                    continue;
                };
                let reached = key != under && key.abs_diff(under) <= REACH as u8;
                if v.string.is_active() && v.age >= chord && reached && on_neck(i, key) {
                    self.voices[i].hold(key);
                    self.stroke(i, key, velocity, true);
                    return;
                }
            }
        }
        let i = self.choose(key);
        self.voices[i].holds = 0;
        self.voices[i].hold(key);
        self.stroke(i, key, velocity, false);
    }

    pub fn note_off(&mut self, key: u8) {
        for i in 0..STRINGS {
            let v = &mut self.voices[i];
            let Some(at) = v.held().iter().rposition(|&k| k == key) else {
                continue;
            };
            let sounding = at + 1 == v.holds;
            v.held.copy_within(at + 1..v.holds, at);
            v.holds -= 1;
            if !sounding {
                continue;
            }
            match v.held().last().copied() {
                // The finger lets go, and the fret still held under it sounds.
                Some(under) => {
                    let velocity = v.velocity;
                    self.stroke(i, under, velocity, true);
                }
                None => v.string.mute(),
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            v.holds = 0;
            v.string.mute();
        }
    }

    /// The string for a new pluck of `key`.
    fn choose(&self, key: u8) -> usize {
        let voices = &self.voices;
        let free = |i: usize| voices[i].holds == 0;
        let reaching = || (0..STRINGS).rev().filter(|&i| on_neck(i, key));
        (0..STRINGS)
            .find(|&i| free(i) && voices[i].key == Some(key))
            .or_else(|| reaching().find(|&i| free(i)))
            .or_else(|| reaching().next())
            // Off the neck: the B tuned down, or the G stretched up.
            .unwrap_or(if key < OPEN[0] { 0 } else { STRINGS - 1 })
    }

    fn stroke(&mut self, i: usize, key: u8, velocity: f32, legato: bool) {
        let fret = f64::from(key) - f64::from(OPEN[i]);
        let hard = f64::from(velocity);
        let stroke = Stroke {
            hz: 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2(),
            fret,
            inharmonicity: INHARMONICITY[i] * (fret / 6.0).exp2(),
            // The recordings' mp is 10 dB under their f.
            amplitude: hard * hard,
            tilt: HARD_TILT + SOFT_TILT * (1.0 - hard),
        };
        let v = &mut self.voices[i];
        (v.tuning, v.tuning_to) = (1.0, 1.0);
        (v.key, v.velocity, v.age) = (Some(key), velocity, 0);
        if legato {
            v.string.legato(&stroke);
        } else {
            v.string.pluck(&stroke);
        }
        v.string.bend(self.bend * self.vibrato_ratio);
    }

    /// The string `key` sounds on.
    pub fn string_of(&self, key: u8) -> Option<usize> {
        let sounds = |v: &Voice| v.key == Some(key) && v.string.is_active();
        self.voices.iter().position(sounds)
    }

    /// The keys that sound or are held under one that does, a bit each.
    pub fn sounding(&self) -> u128 {
        let voices = self.voices.iter().filter(|v| v.string.is_active());
        voices.fold(0, |keys, v| {
            let held = v.held().iter().copied().chain(v.key);
            held.fold(keys, |keys, key| keys | 1 << key.min(127))
        })
    }

    /// Whether it does no work until the next note.
    pub fn rests(&self) -> bool {
        f64::from(self.silent) >= REST_S * self.fs
            && !self.voices.iter().any(|v| v.string.is_active())
    }

    /// Every [`CHUNK`] samples: the bends and the vibrato.
    fn control(&mut self) {
        let follow = |x: &mut f64, to: f64, seconds: f64, near: f64| {
            *x += (to - *x) * (1.0 - (-(CHUNK as f64) / (seconds * self.fs)).exp());
            if (*x - to).abs() < near {
                *x = to;
            }
        };
        if self.bend != self.bend_to {
            follow(&mut self.bend, self.bend_to, BEND_S, 1e-6);
        }
        if self.vibrato > 0.0 || self.vibrato_to > 0.0 {
            follow(&mut self.vibrato, self.vibrato_to, VIBRATO_S, 1e-4);
            if self.vibrato == 0.0 {
                // The next one starts from the note, not partway up a swing.
                (self.vibrato_phase, self.vibrato_ratio) = (0.0, 1.0);
            } else {
                let turn = TAU * VIBRATO_HZ * CHUNK as f64 / self.fs;
                self.vibrato_phase = (self.vibrato_phase + turn) % TAU;
                let up = 0.5 * (1.0 - self.vibrato_phase.cos());
                self.vibrato_ratio = (self.vibrato * VIBRATO_CENTS * up / 1200.0).exp2();
            }
        }
        for v in self.voices.iter_mut().filter(|v| v.string.is_active()) {
            if v.tuning != v.tuning_to {
                follow(&mut v.tuning, v.tuning_to, BEND_S, 1e-6);
            }
            v.string.bend(self.bend * self.vibrato_ratio * v.tuning);
        }
    }

    /// Adds the next samples into `left` and `right`.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let gain = OUTPUT * CENTRE * self.settings.gain;
        let len = left.len();
        let mut done = 0;
        while done < len {
            if self.rests() {
                return;
            }
            if self.at.is_multiple_of(CHUNK) {
                self.control();
            }
            // Up to the next control tick, wherever the host's blocks end: they don't change the sound.
            let n = (CHUNK - self.at % CHUNK).min(len - done);
            let mut mono = [0.0f32; CHUNK];
            let mono = &mut mono[..n];
            for v in &mut self.voices {
                v.string.render(mono);
                v.age = v.age.saturating_add(n as u32);
            }
            let sides = left[done..].iter_mut().zip(&mut right[done..]);
            for (x, (l, r)) in mono.iter().zip(sides) {
                let x = self.tone.process(f64::from(*x));
                let x = self.low_cut.process(self.high_cut.process(x));
                let out = soft_limit(self.dc.process(x * gain) as f32);
                if !out.is_finite() {
                    // Whatever went wrong must not silence the instrument for good.
                    self.reset();
                    return;
                }
                *l += out;
                *r += out;
                self.silent = if out.abs() < SILENCE {
                    self.silent.saturating_add(1)
                } else {
                    0
                };
            }
            done += n;
            self.at += n;
            if self.at == SURVEY {
                self.at = 0;
                for v in &mut self.voices {
                    v.string.survey();
                    if !v.string.is_active() {
                        // Rung out under the finger.
                        v.holds = 0;
                    }
                }
            }
        }
    }
}

fn on_neck(string: usize, key: u8) -> bool {
    (0..=MAX_FRET).contains(&(i32::from(key) - i32::from(OPEN[string])))
}

/// Linear up to 0.75, then bending over to 0.98.
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.75;
    const ROOM: f32 = 0.98 - KNEE;
    if x.abs() <= KNEE {
        return x;
    }
    (KNEE + ROOM * ((x.abs() - KNEE) / ROOM).tanh()).copysign(x)
}
