//! The voices, their pedals and how they are played (strums and rolls), and the body and preamp they share.

use crate::body::BodyModel;
use crate::preamp::PreampModel;
use crate::voice::{Play, Voice};
use crate::{Body, Exciter, MAX_VOICES, NoteSettings, Preamp, flush};

/// The lowest sample rate the models' filters allow; a lower one runs as this.
const MIN_RATE: f32 = 16_000.0;
/// Below this (−140 dBFS) for [`REST_S`] with no voice, the engine rests.
const SILENCE: f32 = 1e-7;
const REST_S: f32 = 0.25;
/// The states are flushed every so many frames.
const FLUSH: u32 = 64;

/// A strummed note that has not sounded yet.
#[derive(Clone, Copy)]
struct Pending {
    key: u8,
    velocity: f32,
    settings: NoteSettings,
    delay: i32,
    full_delay: i32,
    /// Frames its key was down, once it is up again.
    held: Option<i32>,
    damper: f32,
}

/// What a voice does besides sounding.
#[derive(Clone, Copy, Default)]
struct Playing {
    /// Frames to the next stroke of a roll, and which hand plays it.
    roll: i32,
    left_hand: bool,
    /// Frames until a strummed note whose key is already up is let go, and its damper.
    off_in: i32,
    off_damper: f32,
}

/// A TopModel instrument. Everything it needs is allocated in [`Self::new`]; every other method is real-time safe.
pub struct Engine {
    fs: f32,
    voices: Vec<Voice>,
    playing: [Playing; MAX_VOICES],
    polyphony: usize,
    pending: [Option<Pending>; MAX_VOICES],
    /// The notes in `pending`.
    waiting: usize,
    strum: i32,
    strum_delay: i32,
    roll: i32,
    roll_seed: u32,
    since_note_on: i32,
    bend: f32,
    mod_wheel: f32,
    pressure: f32,
    sustain: bool,
    /// 0: the dampers are down; 1: fully lifted.
    lift: f32,
    soft: bool,
    body: Body,
    body_size: f32,
    body_resonance: f32,
    body_mix: f32,
    bodies: [BodyModel; 2],
    preamp: PreampModel,
    /// Keeps chords as loud as notes, gliding.
    chord_level: f32,
    flush_in: u32,
    silent: u32,
}

impl Engine {
    /// An engine at `sample_rate` Hz, with 16 voices, a guitar body and a clean preamp.
    pub fn new(sample_rate: f32) -> Self {
        let fs = sample_rate.max(MIN_RATE);
        let mut seed = 0x1a2b_3c4d_u32;
        let voices = (0..MAX_VOICES).map(|_| {
            seed = seed.wrapping_add(0x6d2b_79f5);
            Voice::new(fs, seed)
        });
        let mut engine = Self {
            fs,
            voices: voices.collect(),
            playing: Default::default(),
            polyphony: MAX_VOICES,
            pending: [None; MAX_VOICES],
            waiting: 0,
            strum: 0,
            strum_delay: 0,
            roll: 0,
            roll_seed: 0x51ed_270b,
            since_note_on: i32::MAX,
            bend: 0.0,
            mod_wheel: 0.0,
            pressure: 0.0,
            sustain: false,
            lift: 0.0,
            soft: false,
            body: Body::Guitar,
            body_size: 1.0,
            body_resonance: 0.5,
            body_mix: 0.7,
            bodies: [BodyModel::new(fs), BodyModel::new(fs)],
            preamp: PreampModel::new(fs),
            chord_level: 1.0,
            flush_in: FLUSH,
            silent: 0,
        };
        engine.apply_body();
        engine
    }

    /// Silences at once: voices, waiting notes, pedals and tails. The sound's settings stay.
    pub fn reset(&mut self) {
        self.voices.iter_mut().for_each(Voice::reset);
        self.playing = Default::default();
        self.pending = [None; MAX_VOICES];
        (self.waiting, self.strum_delay) = (0, 0);
        self.since_note_on = i32::MAX;
        (self.bend, self.pressure) = (0.0, 0.0);
        (self.sustain, self.soft, self.lift) = (false, false, 0.0);
        self.apply_body();
        self.bodies.iter_mut().for_each(BodyModel::reset);
        self.preamp.reset();
        self.chord_level = 1.0;
        self.silent = 0;
    }

    /// The most voices at once, 1..=[`MAX_VOICES`]. The voices above it stop at once.
    pub fn set_polyphony(&mut self, voices: usize) {
        self.polyphony = voices.clamp(1, MAX_VOICES);
        self.voices[self.polyphony..]
            .iter_mut()
            .for_each(Voice::reset);
    }

    /// The voices sounding now.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.is_active()).count()
    }

    /// The keys whose notes sound or wait in a strum, a bit each.
    pub fn sounding(&self) -> u128 {
        let voices = self.voices.iter().filter(|v| v.is_active());
        let waiting = self.pending.iter().flatten().map(|note| note.key);
        (voices.filter_map(Voice::key).chain(waiting)).fold(0, |keys, key| keys | 1 << (key & 127))
    }

    /// Whether the last sound is gone, the body's ring too: [`Self::process`] adds nothing.
    pub fn rests(&self) -> bool {
        self.silent >= (REST_S * self.fs) as u32 && self.idle()
    }

    /// Slides the note on `key` to `semitones` from its pitch, on top of the wheel (two octaves at most, both
    /// together). A note struck later starts at its own pitch.
    pub fn tune(&mut self, key: u8, semitones: f32) {
        let factor = (semitones / 12.0).exp2();
        let voices = self.voices.iter_mut().filter(|v| v.is_active());
        for voice in voices.filter(|v| v.plays(key)) {
            voice.set_tuning(factor);
        }
    }

    /// The pitch wheel, in semitones.
    pub fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend = semitones;
        let factor = (semitones / 12.0).exp2();
        for voice in self.voices.iter_mut().filter(|v| v.is_active()) {
            voice.set_bend(factor);
        }
    }

    /// Vibrato, 0..=1.
    pub fn set_mod_wheel(&mut self, amount: f32) {
        self.mod_wheel = amount.clamp(0.0, 1.0);
        for voice in &mut self.voices {
            voice.set_mod_wheel(self.mod_wheel);
        }
    }

    /// Aftertouch, 0..=1: bows harder, or adds vibrato.
    pub fn set_pressure(&mut self, pressure: f32) {
        self.pressure = pressure;
        for voice in self.voices.iter_mut().filter(|v| v.is_active()) {
            voice.set_pressure(pressure);
        }
    }

    /// Una corda, for the notes to come.
    pub fn set_soft_pedal(&mut self, down: bool) {
        self.soft = down;
    }

    /// Holds the keys that are down now; `damper` is as in [`Self::note_off`].
    pub fn set_sostenuto(&mut self, down: bool, damper: f32) {
        for voice in self.voices.iter_mut().filter(|v| v.is_active()) {
            if down {
                voice.sostenuto = !voice.is_releasing() && !voice.pedalled;
            } else if voice.sostenuto {
                voice.sostenuto = false;
                if voice.pedalled && !self.sustain {
                    voice.note_off(damper, 1.0 - self.lift);
                }
            }
        }
    }

    /// The sustain pedal, 0..=1: from about a fifth of the way the dampers lift, and halfway they are clear.
    pub fn set_sustain(&mut self, position: f32, damper: f32) {
        self.lift = ((position - 0.18) / 0.32).clamp(0.0, 1.0);
        let down = self.lift >= 1.0;
        for voice in &mut self.voices {
            voice.set_damper(1.0 - self.lift);
            if !down && voice.is_active() && voice.pedalled && !voice.sostenuto {
                voice.note_off(damper, 1.0 - self.lift);
            }
        }
        if self.sustain != down {
            self.sustain = down;
            self.apply_body();
        }
    }

    /// How keys are played: `strokes` a second while one is held (0: one stroke), and the seconds between the notes of
    /// a chord.
    pub fn set_playing(&mut self, strokes: f32, strum: f32) {
        self.roll = if strokes > 0.0 {
            ((self.fs / strokes) as i32).max(1)
        } else {
            0
        };
        self.strum = (f64::from(strum) * f64::from(self.fs)) as i32;
    }

    /// Moves the notes that sound between their two shapes.
    pub fn set_morph(&mut self, amount: f32) {
        for voice in self.voices.iter_mut().filter(|v| v.is_active()) {
            voice.set_morph(amount);
        }
    }

    /// The body: `size` 0.5..=2, `resonance` and `mix` 0..=1.
    pub fn set_body(&mut self, body: Body, size: f32, resonance: f32, mix: f32) {
        (self.body, self.body_size) = (body, size);
        (self.body_resonance, self.body_mix) = (resonance, mix);
        self.apply_body();
    }

    fn apply_body(&mut self) {
        let (mut resonance, mut mix) = (self.body_resonance, self.body_mix);
        // With the dampers up the whole soundboard answers.
        if self.sustain {
            resonance = (resonance * 1.15 + 0.05).min(1.0);
            mix = (mix * 1.08).min(1.0);
        }
        for body in &mut self.bodies {
            body.configure(self.body, self.body_size, resonance, mix);
        }
    }

    /// The preamp: `drive` and `tone` 0..=1, `level` 0..=2.
    pub fn set_preamp(&mut self, preamp: Preamp, drive: f32, tone: f32, level: f32) {
        self.preamp.configure(preamp, drive, tone, level);
    }

    /// Strikes `key` with `velocity` in (0, 1].
    pub fn note_on(&mut self, key: u8, velocity: f32, settings: &NoteSettings) {
        self.silent = 0;
        // Keys pressed together strum one after the other.
        let together = self.since_note_on < (0.03 * self.fs) as i32;
        if together {
            let next = self.strum_delay + self.strum - self.since_note_on;
            self.strum_delay = if self.strum > 0 { next.max(0) } else { 0 };
        } else {
            self.strum_delay = 0;
        }
        self.since_note_on = 0;
        let slot = self.pending.iter_mut().find(|p| p.is_none());
        match slot {
            Some(slot) if self.strum_delay > 0 => {
                self.waiting += 1;
                *slot = Some(Pending {
                    key,
                    velocity,
                    settings: *settings,
                    delay: self.strum_delay,
                    full_delay: self.strum_delay,
                    held: None,
                    damper: 0.35,
                });
            }
            _ => {
                self.start(key, velocity, *settings);
            }
        }
    }

    /// Lets `key` go: `damper`, 0.05..=1, is how short its string then rings.
    pub fn note_off(&mut self, key: u8, damper: f32) {
        // Not strummed yet: it will sound for as long as the key was down.
        let waiting =
            (self.pending.iter_mut().flatten()).find(|p| p.key == key && p.held.is_none());
        if let Some(note) = waiting {
            note.held = Some((note.full_delay - note.delay).max(1));
            note.damper = damper;
            return;
        }
        for i in 0..self.polyphony {
            if self.voices[i].plays(key) && !self.voices[i].is_releasing() {
                self.release(i, damper);
            }
        }
    }

    /// Lets every key and pedal go.
    pub fn all_notes_off(&mut self, damper: f32) {
        self.pending = [None; MAX_VOICES];
        self.waiting = 0;
        for voice in &mut self.voices {
            (voice.pedalled, voice.sostenuto) = (false, false);
            voice.note_off(damper, 1.0);
        }
        (self.sustain, self.lift) = (false, 0.0);
        self.apply_body();
    }

    fn release(&mut self, i: usize, damper: f32) {
        let voice = &mut self.voices[i];
        if self.sustain || voice.sostenuto {
            voice.pedalled = true;
        } else {
            voice.note_off(damper, 1.0 - self.lift);
        }
    }

    /// Starts a note on the best voice, which it returns.
    fn start(&mut self, key: u8, mut velocity: f32, mut settings: NoteSettings) -> usize {
        if self.soft {
            // Softer felt stays on the string longer and pushes it harder: strike much lighter.
            velocity *= 0.55;
            settings.hardness *= 0.8;
            settings.click *= 0.6;
        }
        let i = self.pick(key);
        self.playing[i] = Playing {
            roll: self.roll,
            left_hand: self.playing[i].left_hand,
            ..Playing::default()
        };
        let play = Play {
            bend: (self.bend / 12.0).exp2(),
            mod_wheel: self.mod_wheel,
            pressure: self.pressure,
        };
        self.voices[i].note_on(key, velocity, &settings, play);
        i
    }

    /// The voice for `key`: its own if it still sounds, a free one, the quietest released one, the quietest the pedal
    /// holds, or the oldest.
    fn pick(&self, key: u8) -> usize {
        let voices = &self.voices[..self.polyphony];
        let quietest = |wanted: fn(&Voice) -> bool| {
            (voices.iter().enumerate())
                .filter(|(_, v)| wanted(v))
                .min_by(|a, b| a.1.energy().total_cmp(&b.1.energy()))
                .map(|(i, _)| i)
        };
        let oldest = || {
            let mut best = 0;
            for (i, v) in voices.iter().enumerate() {
                if v.note_age() > voices[best].note_age() {
                    best = i;
                }
            }
            best
        };
        (voices.iter().position(|v| v.plays(key)))
            .or_else(|| voices.iter().position(|v| !v.is_active()))
            .or_else(|| quietest(Voice::is_releasing))
            .or_else(|| {
                let held = || quietest(|v| v.pedalled);
                self.sustain.then(held).flatten()
            })
            .unwrap_or_else(oldest)
    }

    /// One frame of strums and rolls.
    fn advance(&mut self) {
        self.since_note_on = self.since_note_on.saturating_add(1);
        if self.waiting > 0 {
            for p in 0..MAX_VOICES {
                let Some(note) = &mut self.pending[p] else {
                    continue;
                };
                note.delay -= 1;
                if note.delay > 0 {
                    continue;
                }
                let due = *note;
                self.pending[p] = None;
                self.waiting -= 1;
                let i = self.start(due.key, due.velocity, due.settings);
                if let Some(held) = due.held {
                    self.playing[i].off_in = held;
                    self.playing[i].off_damper = due.damper;
                }
            }
        }
        for i in 0..self.polyphony {
            if !self.voices[i].is_active() {
                continue;
            }
            if self.playing[i].off_in > 0 {
                self.playing[i].off_in -= 1;
                if self.playing[i].off_in == 0 {
                    self.release(i, self.playing[i].off_damper);
                }
            }
            let voice = &mut self.voices[i];
            // A bow is moving already; anything else can be rolled.
            if self.roll > 0
                && !voice.is_releasing()
                && !voice.pedalled
                && voice.exciter() != Exciter::Bow
            {
                let playing = &mut self.playing[i];
                playing.roll -= 1;
                if playing.roll <= 0 {
                    // Two hands: every other stroke a little lighter, and never quite on time.
                    let seed = self.roll_seed.wrapping_mul(1_664_525);
                    self.roll_seed = seed.wrapping_add(1_013_904_223);
                    let random = (self.roll_seed >> 8) as f32 / 16_777_216.0;
                    playing.left_hand = !playing.left_hand;
                    playing.roll = ((self.roll as f32 * (0.96 + 0.08 * random)) as i32).max(1);
                    let hand = if playing.left_hand { 0.86 } else { 1.0 };
                    let velocity = voice.played_velocity() * (hand - 0.08 * random);
                    voice.strike_again(velocity.clamp(0.02, 1.0));
                }
            }
        }
    }

    /// Whether nothing sounds or waits to.
    fn idle(&self) -> bool {
        self.waiting == 0 && !self.voices.iter().any(Voice::is_active)
    }

    /// Renders one block at `level` and adds it into `left` and `right`. With nothing sounding and the body's ring
    /// gone it does no work.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], level: f32) {
        if self.rests() {
            let frames = i32::try_from(left.len()).unwrap_or(i32::MAX);
            self.since_note_on = self.since_note_on.saturating_add(frames);
            return;
        }
        for (l, r) in left.iter_mut().zip(right) {
            let [out_l, out_r] = self.frame().map(|x| soft_limit(x * level));
            if !(out_l + out_r).is_finite() {
                // Whatever went wrong must not silence the instrument for good.
                self.reset();
                return;
            }
            *l += out_l;
            *r += out_r;
            self.silent = if out_l.abs().max(out_r.abs()) < SILENCE {
                self.silent.saturating_add(1)
            } else {
                0
            };
        }
    }

    fn frame(&mut self) -> [f32; 2] {
        self.advance();
        self.flush_in -= 1;
        if self.flush_in == 0 {
            self.flush_in = FLUSH;
            self.bodies.iter_mut().for_each(BodyModel::flush);
            self.preamp.flush();
        }

        // The strings drive each other through the bridge, more with the dampers up.
        let ring = if self.body == Body::Off {
            0.0
        } else {
            self.body_resonance
        };
        let coupling = ring * self.body_mix * 0.010 * if self.sustain { 2.2 } else { 1.0 };
        let voices = &mut self.voices[..self.polyphony];
        let bridge: f32 = voices.iter().map(Voice::contact).sum();
        let mut sum = [0.0; 2];
        let mut active = 0;
        for voice in voices.iter_mut().filter(|v| v.is_active()) {
            active += 1;
            let sound = voice.process(coupling * (bridge - voice.contact()));
            // Low keys a little left, high ones a little right.
            let key = f32::from(voice.key().unwrap_or(60));
            let pan = ((key - 60.0) * (0.35 / 48.0)).clamp(-0.35, 0.35);
            sum[0] += sound * (1.0 - pan);
            sum[1] += sound * (1.0 + pan);
        }
        let chord = if active > 1 {
            1.0 / (active as f32).sqrt()
        } else {
            1.0
        };
        self.chord_level += 0.0015 * (chord - self.chord_level);
        let [body_l, body_r] = &mut self.bodies;
        let frame = [
            body_l.process(flush(sum[0] * self.chord_level)),
            body_r.process(flush(sum[1] * self.chord_level)),
        ];
        self.preamp.process(frame)
    }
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
