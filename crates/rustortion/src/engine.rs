//! The amp: the input's cuts, the stages in one of three orders at a higher rate, the equalizer and the cabinet.

use crate::cab::Cab;
use crate::filters::{Cut, from_db};
use crate::oversample::{MOST, Oversampler};
use crate::stages::{
    self, BANDS, BLOCK, Class, Clipper, Compressor, Eq, Gate, Model, Power, Preamp, Saturator, Tone,
};

/// The samples worked on at once.
const CHUNK: usize = BLOCK / MOST;
/// Copies of the first preamp in a row, at most.
pub const CASCADE: usize = 4;

/// What the stages are in a row as. The gate is always right before the compressor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Compressor, preamp 1, tone, preamp 2.
    CompFirst,
    /// Preamp 1, tone, compressor, preamp 2.
    CompMiddle,
    /// Compressor, preamp 1, preamp 2, tone.
    ToneLast,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreampSettings {
    /// None: off.
    pub clipper: Option<Clipper>,
    pub gain: f32,
    pub bias: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub stereo: bool,
    /// 1, 2, 4 or 8.
    pub oversampling: usize,
    pub input_db: f32,
    pub low_cut: Option<f32>,
    pub high_cut: Option<f32>,
    pub order: Order,
    pub gate_db: Option<f32>,
    pub gate_hold_ms: f32,
    pub gate_release_ms: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_makeup_db: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub preamp_1: PreampSettings,
    pub cascade: usize,
    pub preamp_2: PreampSettings,
    pub model: Model,
    pub tone: [f32; 3],
    pub presence: f32,
    pub power: Option<Class>,
    pub power_drive: f32,
    pub sag: f32,
    pub saturate: bool,
    pub sat_drives: [f32; 3],
    pub sat_levels: [f32; 3],
    pub sat_low_hz: f32,
    pub sat_high_hz: f32,
    pub eq_db: [f32; BANDS],
    /// Its place in [`crate::cab::NAMES`].
    pub cab: usize,
    pub output_db: f32,
}

/// The stages that run at the higher rate.
struct Stages {
    gate: Gate,
    comp: Compressor,
    preamp_1: [Preamp; CASCADE],
    preamp_2: Preamp,
    tone: Tone,
    power: Power,
    saturator: Saturator,
}

impl Stages {
    fn new(rate: f32) -> Self {
        Self {
            gate: Gate::new(rate),
            comp: Compressor::new(rate),
            preamp_1: [Preamp::new(rate); CASCADE],
            preamp_2: Preamp::new(rate),
            tone: Tone::new(rate),
            power: Power::new(rate),
            saturator: Saturator::new(rate),
        }
    }

    fn set(&mut self, s: &Settings) {
        self.gate.set(s.gate_db, s.gate_hold_ms, s.gate_release_ms);
        self.comp.set(
            s.comp_threshold_db,
            s.comp_ratio,
            s.comp_makeup_db,
            s.comp_attack_ms,
            s.comp_release_ms,
        );
        if let Some(clipper) = s.preamp_1.clipper {
            (self.preamp_1.iter_mut())
                .for_each(|p| p.set(clipper, s.preamp_1.gain, s.preamp_1.bias));
        }
        if let Some(clipper) = s.preamp_2.clipper {
            (self.preamp_2).set(clipper, s.preamp_2.gain, s.preamp_2.bias);
        }
        self.tone.set(s.model, s.tone, s.presence);
        if let Some(class) = s.power {
            self.power.set(class, s.power_drive, s.sag);
        }
        (self.saturator).set(s.sat_drives, s.sat_levels, s.sat_low_hz, s.sat_high_hz);
    }

    fn process(&mut self, s: &Settings, x: &mut [f32]) {
        if s.order != Order::CompMiddle {
            self.dynamics(s, x);
        }
        if s.preamp_1.clipper.is_some() {
            let cascade = &mut self.preamp_1[..s.cascade.clamp(1, CASCADE)];
            cascade.iter_mut().for_each(|p| p.process(x));
        }
        if s.order != Order::ToneLast {
            self.tone.process(x);
        }
        if s.order == Order::CompMiddle {
            self.dynamics(s, x);
        }
        if s.preamp_2.clipper.is_some() {
            self.preamp_2.process(x);
        }
        if s.order == Order::ToneLast {
            self.tone.process(x);
        }
        if s.power.is_some() {
            self.power.process(x);
        }
        if s.saturate {
            self.saturator.process(x);
        }
    }

    fn dynamics(&mut self, s: &Settings, x: &mut [f32]) {
        self.gate.process(x);
        self.comp.process(x, s.oversampling);
    }

    fn reset(&mut self) {
        self.gate.reset();
        self.comp.reset();
        self.preamp_1.iter_mut().for_each(Preamp::reset);
        self.preamp_2.reset();
        self.tone.reset();
        self.power.reset();
        self.saturator.reset();
    }
}

/// One side.
struct Side {
    low_cut: Cut,
    high_cut: Cut,
    over: Oversampler,
    stages: Stages,
    eq: Eq,
    cab: Cab,
}

impl Side {
    fn new(rate: f32) -> Self {
        Self {
            low_cut: Cut::default(),
            high_cut: Cut::default(),
            over: Oversampler::default(),
            stages: Stages::new(rate),
            eq: Eq::default(),
            cab: Cab::new(rate),
        }
    }

    /// `x`: at most [`CHUNK`] samples.
    fn process(&mut self, s: &Settings, x: &mut [f32]) {
        if s.low_cut.is_some() {
            (x.iter_mut()).for_each(|x| *x = self.low_cut.high_pass(*x));
        }
        if s.high_cut.is_some() {
            (x.iter_mut()).for_each(|x| *x = self.high_cut.low_pass(*x));
        }
        let times = s.oversampling;
        let mut fast = [0.0; BLOCK];
        let fast = &mut fast[..x.len() * times];
        fast[..x.len()].copy_from_slice(x);
        self.over.up(fast, times);
        self.stages.process(s, fast);
        self.over.down(fast, times);
        x.copy_from_slice(&fast[..x.len()]);
        self.eq.process(x);
        self.cab.process(x);
    }

    fn reset(&mut self) {
        self.low_cut.reset();
        self.high_cut.reset();
        self.over.reset();
        self.stages.reset();
        self.eq.reset();
        self.cab.reset();
    }
}

/// A gain that moves to where it is set without a click.
#[derive(Clone, Copy)]
struct Glide {
    now: f32,
    to: f32,
}

impl Glide {
    #[inline]
    fn next(&mut self, share: f32) -> f32 {
        self.now += (self.to - self.now) * share;
        self.now
    }
}

/// Nothing louder than this (−120 dB) goes in or comes out of an amp that rests.
const SILENCE: f32 = 1e-6;

pub struct Engine {
    rate: f32,
    set: Option<Settings>,
    sides: [Side; 2],
    input: Glide,
    output: Glide,
    /// How far a gain goes to its aim in a sample.
    glide: f32,
    /// Samples of silence in and out.
    quiet: u32,
    rests: bool,
}

impl Engine {
    pub fn new(rate: f32) -> Self {
        stages::prepare();
        let glide = Glide { now: 1.0, to: 1.0 };
        Self {
            rate,
            set: None,
            sides: [Side::new(rate), Side::new(rate)],
            input: glide,
            output: glide,
            glide: 1.0 - crate::filters::decay(5.0, rate),
            quiet: 0,
            rests: true,
        }
    }

    /// Allocates nothing.
    pub fn set(&mut self, s: &Settings) {
        let old = self.set.replace(*s);
        self.input.to = from_db(s.input_db);
        self.output.to = from_db(s.output_db);
        if old.is_none() {
            (self.input.now, self.output.now) = (self.input.to, self.output.to);
        }
        for side in &mut self.sides {
            if old.is_none_or(|o| o.oversampling != s.oversampling) {
                side.stages = Stages::new(self.rate * s.oversampling as f32);
                side.over.reset();
            }
            if let Some(hz) = s.low_cut {
                side.low_cut.tune(hz, self.rate);
            }
            if let Some(hz) = s.high_cut {
                side.high_cut.tune(hz, self.rate);
            }
            side.stages.set(s);
            side.eq.set(s.eq_db, self.rate);
            side.cab.set(s.cab);
        }
        // The right side stood still in mono.
        if s.stereo && old.is_some_and(|o| !o.stereo) {
            self.sides[1].reset();
        }
    }

    pub fn reset(&mut self) {
        self.sides.iter_mut().for_each(Side::reset);
        (self.input.now, self.output.now) = (self.input.to, self.output.to);
        (self.quiet, self.rests) = (0, true);
    }

    /// Whether it is silent, and stays so until something comes in.
    pub fn rests(&self) -> bool {
        self.rests
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            self.chunk(l, r);
        }
    }

    fn chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(s) = self.set else { return };
        let loud = |x: &[f32]| x.iter().any(|x| x.abs() > SILENCE);
        let heard = loud(left) || loud(right);
        if self.rests && !heard {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        self.rests = false;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = self.input.next(self.glide);
            if s.stereo {
                *l *= gain;
                *r *= gain;
            } else {
                *l = 0.5 * (*l + *r) * gain;
            }
        }
        let [a, b] = &mut self.sides;
        a.process(&s, left);
        if s.stereo {
            b.process(&s, right);
        } else {
            right.copy_from_slice(left);
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = self.output.next(self.glide);
            *l *= gain;
            *r *= gain;
        }
        // Something broken came in: it must not ring on.
        if left.iter().chain(right.iter()).any(|x| !x.is_finite()) {
            left.fill(0.0);
            right.fill(0.0);
            self.reset();
            return;
        }
        if heard || loud(left) || loud(right) {
            self.quiet = 0;
        } else {
            self.quiet += left.len() as u32;
            if self.quiet as f32 > 0.25 * self.rate {
                self.reset();
            }
        }
    }
}
