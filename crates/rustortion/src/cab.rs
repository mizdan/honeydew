//! The speaker cabinets: recorded impulse responses by Jesterdyne (`cabs/`, their makers' terms in
//! THIRD_PARTY_NOTICES.md), and the convolution that plays through one. Each file is a scale (f32) and 44.1 kHz
//! samples (i16), at most 50 ms, scaled to unity over a guitar's band and without the silence ahead of the sound.
//!
//! A response's first [`PART`] samples are convolved as they are, so that nothing is late; the rest, by then a block
//! ago, part by part through the [Fourier transform](crate::fft), for a tenth of the work.

use std::sync::{Arc, Mutex};

use crate::fft::{Fft, SIZE, Spectrum};

const SOURCE_RATE: f64 = 44_100.0;
/// Source samples of the resampler's ring kept ahead of a response that starts at once: without them it would bend.
const AHEAD: usize = 8;

pub const NAMES: [&str; 14] = [
    "Off",
    "1x8 Tweed",
    "1x12 AC15",
    "2x12 AC30",
    "2x12 Black",
    "4x10 Tweed",
    "4x12 Classic",
    "4x12 Vintage",
    "V30 SM57",
    "V30 SC450",
    "V30 E606",
    "Celestion 606",
    "Celestion BD300",
    "Jensen SM57",
];

const FILES: [&[u8]; NAMES.len() - 1] = [
    include_bytes!("../cabs/1x8-tweed.cab"),
    include_bytes!("../cabs/1x12-ac15.cab"),
    include_bytes!("../cabs/2x12-ac30.cab"),
    include_bytes!("../cabs/2x12-black-panel.cab"),
    include_bytes!("../cabs/4x10-tweed.cab"),
    include_bytes!("../cabs/4x12-classic.cab"),
    include_bytes!("../cabs/4x12-vintage.cab"),
    include_bytes!("../cabs/v30-sm57.cab"),
    include_bytes!("../cabs/v30-sc450.cab"),
    include_bytes!("../cabs/v30-e606.cab"),
    include_bytes!("../cabs/celestion-606.cab"),
    include_bytes!("../cabs/celestion-bd300.cab"),
    include_bytes!("../cabs/jensen-sm57.cab"),
];

/// The samples of a part.
const PART: usize = SIZE / 2;
const LANES: usize = 8;

/// A cabinet's response at one rate.
pub struct Response {
    /// The first part, last sample first.
    start: [f32; PART],
    /// The transforms of the others.
    rest: Vec<Spectrum>,
}

impl Response {
    fn new(samples: &[f32], fft: &Fft) -> Self {
        let mut start = [0.0; PART];
        for (to, &x) in start.iter_mut().rev().zip(samples) {
            *to = x;
        }
        let rest = samples.chunks(PART).skip(1).map(|part| {
            let mut x = [0.0; SIZE];
            x[..part.len()].copy_from_slice(part);
            fft.forward(&x)
        });
        Self {
            start,
            rest: rest.collect(),
        }
    }
}

/// By their places in [`NAMES`]: the first is a wire.
pub struct Responses {
    all: Vec<Response>,
    fft: Fft,
}

/// The responses at `rate`, worked out once for all the amps.
fn responses(rate: f32) -> Arc<Responses> {
    static MADE: Mutex<Vec<(u32, Arc<Responses>)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let key = rate.to_bits();
    if let Some((_, found)) = made.iter().find(|(k, _)| *k == key) {
        return found.clone();
    }
    let fft = Fft::default();
    let cabs = FILES.map(|file| at_rate(file, f64::from(rate)));
    let new = Arc::new(Responses {
        all: (std::iter::once(&vec![1.0]).chain(&cabs))
            .map(|samples| Response::new(samples, &fft))
            .collect(),
        fft,
    });
    made.push((key, new.clone()));
    new
}

fn at_rate(file: &[u8], rate: f64) -> Vec<f32> {
    let (scale, samples) = file.split_first_chunk().expect("a cabinet has its scale");
    let scale = f64::from(f32::from_le_bytes(*scale));
    let source: Vec<f64> = (samples.as_chunks().0.iter())
        .map(|&b| scale * f64::from(i16::from_le_bytes(b)))
        .collect();
    if rate == SOURCE_RATE {
        source.iter().map(|&x| x as f32).collect()
    } else {
        resampled(&source, rate)
    }
}

/// By a windowed sinc, its gain kept.
fn resampled(source: &[f64], rate: f64) -> Vec<f32> {
    use std::f64::consts::PI;
    const HALF: f64 = 32.0;
    let step = SOURCE_RATE / rate;
    let band = (1.0 / step).min(1.0);
    let len = ((source.len() + AHEAD) as f64 / step).ceil() as usize;
    let value = |n: usize| {
        let at = n as f64 * step - AHEAD as f64;
        let from = (at - HALF).ceil().max(0.0) as usize;
        let to = ((at + HALF).floor().max(-1.0) + 1.0) as usize;
        let sum: f64 = (from..to.min(source.len()))
            .map(|k| {
                let d = at - k as f64;
                let x = PI * d * band;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                source[k] * sinc * (0.5 * PI * d / HALF).cos().powi(2)
            })
            .sum();
        (sum * band * step) as f32
    };
    (0..len).map(value).collect()
}

fn dot(a: &[f32], b: &[f32; PART]) -> f32 {
    let mut sum = [0.0f32; LANES];
    for (a, b) in (a.as_chunks::<LANES>().0.iter()).zip(b.as_chunks::<LANES>().0) {
        for k in 0..LANES {
            sum[k] = crate::filters::mul_add(a[k], b[k], sum[k]);
        }
    }
    sum.iter().sum()
}

/// One channel through a cabinet. It keeps what went in, so that another cabinet takes over without a gap.
pub struct Cab {
    responses: Arc<Responses>,
    /// Places in [`NAMES`]: the one that is set takes over from `now` at the next block, and `now` from `before`.
    set: usize,
    now: usize,
    before: usize,
    /// How far the change from `before` to `now` is.
    turn: f32,
    turn_step: f32,
    /// The last whole block, then the one coming in, `filled` samples of it.
    heard: [f32; SIZE],
    filled: usize,
    /// The transforms of the last blocks, each with the one before it; the newest is at `newest`.
    past: Vec<Spectrum>,
    newest: usize,
    /// What the parts but the first of `now` and `before` give this block.
    tail: [f32; PART],
    old_tail: [f32; PART],
}

impl Cab {
    pub fn new(rate: f32) -> Self {
        let responses = responses(rate);
        let longest = responses.all.iter().map(|r| r.rest.len()).max();
        Self {
            past: vec![Spectrum::ZERO; longest.unwrap_or(0).max(1)],
            responses,
            set: 0,
            now: 0,
            before: 0,
            turn: 1.0,
            turn_step: 1.0 / (0.01 * rate),
            heard: [0.0; SIZE],
            filled: 0,
            newest: 0,
            tail: [0.0; PART],
            old_tail: [0.0; PART],
        }
    }

    pub fn set(&mut self, cab: usize) {
        self.set = cab.min(NAMES.len() - 1);
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let mut x = x;
        while !x.is_empty() {
            let (part, later) = x.split_at_mut(x.len().min(PART - self.filled));
            let all = &self.responses.all;
            let (now, before) = (&all[self.now], &all[self.before]);
            let from = PART + self.filled;
            self.heard[from..from + part.len()].copy_from_slice(part);
            for (i, x) in part.iter_mut().enumerate() {
                let at = self.filled + i;
                let heard = &self.heard[at + 1..at + 1 + PART];
                *x = dot(heard, &now.start) + self.tail[at];
                if self.turn < 1.0 {
                    let old = dot(heard, &before.start) + self.old_tail[at];
                    *x = old + (*x - old) * self.turn;
                    self.turn += self.turn_step;
                }
            }
            self.filled += part.len();
            if self.filled == PART {
                self.next_block();
            }
            x = later;
        }
    }

    fn next_block(&mut self) {
        self.newest = (self.newest + 1) % self.past.len();
        self.past[self.newest] = self.responses.fft.forward(&self.heard);
        self.heard.copy_within(PART.., 0);
        self.filled = 0;
        if self.turn >= 1.0 && self.set != self.now {
            (self.before, self.now, self.turn) = (self.now, self.set, 0.0);
        }
        self.tail = self.tail_of(self.now);
        if self.turn < 1.0 {
            self.old_tail = self.tail_of(self.before);
        }
    }

    fn tail_of(&self, cab: usize) -> [f32; PART] {
        let rest = &self.responses.all[cab].rest;
        if rest.is_empty() {
            return [0.0; PART];
        }
        let mut sum = Spectrum::ZERO;
        let (after, until) = self.past.split_at(self.newest + 1);
        for (part, heard) in rest
            .iter()
            .zip(after.iter().rev().chain(until.iter().rev()))
        {
            sum.add_product(part, heard);
        }
        let x = self.responses.fft.inverse(&sum);
        std::array::from_fn(|i| x[PART + i])
    }

    pub fn reset(&mut self) {
        self.heard.fill(0.0);
        self.past.fill(Spectrum::ZERO);
        (self.tail, self.old_tail) = ([0.0; PART], [0.0; PART]);
        (self.now, self.turn) = (self.set, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(cab: usize, rate: f64) -> Vec<f32> {
        at_rate(FILES[cab], rate)
    }

    fn gain_db(response: &[f32], hz: f64, rate: f64) -> f64 {
        let turn = std::f64::consts::TAU * hz / rate;
        let (re, im) = (response.iter().enumerate()).fold((0.0, 0.0), |(re, im), (i, &x)| {
            let (sin, cos) = (turn * i as f64).sin_cos();
            (re + f64::from(x) * cos, im + f64::from(x) * sin)
        });
        20.0 * re.hypot(im).log10()
    }

    #[test]
    fn a_cabinet_sounds_the_same_at_every_rate() {
        for rate in [22_050.0, 48_000.0, 96_000.0] {
            for k in 0..FILES.len() {
                let (source, other) = (at(k, 44_100.0), at(k, rate));
                for hz in [80.0, 200.0, 440.0, 1_000.0, 2_500.0, 5_000.0] {
                    let (a, b) = (gain_db(&source, hz, 44_100.0), gain_db(&other, hz, rate));
                    assert!((a - b).abs() < 0.3, "{} {rate} {hz}: {a} {b}", NAMES[k + 1]);
                }
            }
        }
    }

    fn noise(len: usize) -> Vec<f32> {
        let mut seed = 1u32;
        let next = |_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 32_768.0 - 1.0
        };
        (0..len).map(next).collect()
    }

    /// Sample by sample as the plain convolution, whatever the blocks, and nothing late.
    #[test]
    fn it_plays_the_response_and_none_leaves_the_sound_alone() {
        let x = noise(6_000);
        for cab in 0..NAMES.len() {
            let response = match cab {
                0 => vec![1.0],
                k => at(k - 1, 48_000.0),
            };
            let mut played = Cab::new(48_000.0);
            played.set(cab);
            played.reset();
            let mut y = x.clone();
            y.chunks_mut(97).for_each(|part| played.process(part));
            for i in (0..x.len()).step_by(59) {
                let taps = response.iter().zip(x[..=i].iter().rev());
                let want: f64 = taps.map(|(&a, &b)| f64::from(a) * f64::from(b)).sum();
                let off = (f64::from(y[i]) - want).abs();
                assert!(off < 2e-5, "{} {i}: off by {off}", NAMES[cab]);
            }
        }
    }

    /// The new cabinet has heard what came before it, and fades in.
    #[test]
    fn a_change_of_cabinet_ends_as_if_it_had_always_been_there() {
        let x = noise(9_600);
        let play = |change_at: usize| {
            let mut cab = Cab::new(48_000.0);
            cab.set(3);
            cab.reset();
            let mut y = x.clone();
            for (i, part) in y.chunks_mut(100).enumerate() {
                if i == change_at {
                    cab.set(9);
                }
                cab.process(part);
            }
            y
        };
        let (early, late, never) = (play(0), play(40), play(1_000));
        assert_eq!(late[..4_000], never[..4_000]);
        let settled = early[4_700..].iter().zip(&late[4_700..]);
        assert!(settled.clone().all(|(a, b)| (a - b).abs() < 2e-5));
    }
}
