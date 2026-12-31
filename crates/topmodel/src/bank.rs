//! The resonator's modes in lanes: every mode is two rotating, decaying phasors (the string's two polarizations), and
//! all of them take the same input, so eight run at once. Plain loops over fixed arrays, which the compiler turns into
//! SSE, AVX, NEON or WebAssembly SIMD.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::{MAX_MODES, flush, mul_add};

const LANES: usize = 8;
const BLOCKS: usize = MAX_MODES / LANES;
/// Only a broken input swings a mode this far: the resonator stops pushing long before.
const BROKEN: f32 = 40.0;
/// Below this squared swing (−100 dB) a mode is silent.
const REST: f32 = 1e-10;

type Lanes = [f32; LANES];

/// A mode's constants, as [`Bank::load`] takes them.
#[derive(Clone, Copy, Default)]
pub struct Constants {
    pub active: bool,
    pub freq: f32,
    pub freq2: f32,
    pub r: f32,
    pub r2: f32,
    pub exc: f32,
    pub pickup: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, Default)]
#[repr(align(32))]
struct Block {
    // State.
    x: Lanes,
    y: Lanes,
    x2: Lanes,
    y2: Lanes,
    // Rotation and decay per sample, in one.
    cos: Lanes,
    sin: Lanes,
    cos2: Lanes,
    sin2: Lanes,
    r: Lanes,
    r2: Lanes,
    /// The velocity at the contact point per swing.
    speed: Lanes,
    speed2: Lanes,
    // Coupling.
    exc: Lanes,
    push: Lanes,
    pickup: Lanes,
    gain: Lanes,
    /// 1 for an active mode, else 0.
    on: Lanes,
    freq: Lanes,
    freq2: Lanes,
    /// All its modes are still, and stay so until [`Bank::wake`].
    rests: bool,
}

/// What one sample of the bank gives.
#[derive(Clone, Copy, Default)]
pub struct Output {
    pub pickup: f32,
    /// The velocity at the contact point.
    pub contact: f32,
}

/// How far the modes swing.
#[derive(Clone, Copy, Default)]
pub struct Survey {
    /// Σ |x| over both polarizations.
    pub energy: f32,
    /// The widest mode's squared swing.
    pub widest: f32,
}

#[derive(Clone, Default)]
pub struct Bank {
    blocks: [Block; BLOCKS],
    /// The blocks up to the last active mode.
    used: usize,
}

/// sin(x) for |x| ≤ π/2, to about 1e-7.
#[inline(always)]
fn sin_quarter(x: f32) -> f32 {
    let z = x * x;
    let tail = 8.333_333e-3 + z * (-1.984_127e-4 + z * (2.755_732e-6 - z * 2.505_211e-8));
    x + x * z * (-1.666_666_7e-1 + z * tail)
}

/// (cos w, sin w) for 0 ≤ w ≤ π. The sine keeps its relative precision near 0, so low modes stay in tune.
#[inline(always)]
fn cos_sin(w: f32) -> (f32, f32) {
    let folded = if w > FRAC_PI_2 { PI - w } else { w };
    (sin_quarter(FRAC_PI_2 - w), sin_quarter(folded))
}

impl Bank {
    pub fn reset(&mut self) {
        for b in &mut self.blocks {
            (b.x, b.y) = Default::default();
            (b.x2, b.y2) = Default::default();
        }
    }

    /// Scales mode `i`'s movement by `keep(i)`.
    pub fn damp(&mut self, keep: impl Fn(usize) -> f32) {
        for (i, b) in self.blocks.iter_mut().enumerate() {
            for j in 0..LANES {
                let k = keep(i * LANES + j);
                b.x[j] *= k;
                b.y[j] *= k;
                b.x2[j] *= k;
                b.y2[j] *= k;
            }
        }
    }

    /// Takes the modes' constants, but for the rotations ([`Self::tune`]). An inactive mode neither moves nor sounds,
    /// and keeps its state.
    pub fn load(&mut self, mode: impl Fn(usize) -> Constants) {
        self.used = 0;
        for (i, b) in self.blocks.iter_mut().enumerate() {
            for j in 0..LANES {
                let m = mode(i * LANES + j);
                let on = if m.active { 1.0 } else { 0.0 };
                b.on[j] = on;
                b.freq[j] = m.freq * on;
                b.freq2[j] = m.freq2 * on;
                (b.r[j], b.r2[j]) = if m.active { (m.r, m.r2) } else { (1.0, 1.0) };
                b.exc[j] = m.exc * on;
                b.pickup[j] = m.pickup * on;
                b.gain[j] = m.gain * on;
                b.push[j] = b.exc[j] * b.gain[j];
                if m.active {
                    self.used = i + 1;
                }
            }
        }
    }

    /// Turns every mode at `ratio` times its frequency, at most `highest` Hz.
    pub fn tune(&mut self, ratio: f32, highest: f32, sample_rate: f32) {
        let step = std::f32::consts::TAU / sample_rate;
        for b in &mut self.blocks[..self.used] {
            for j in 0..LANES {
                let (f, f2) = (b.freq[j] * ratio, b.freq2[j] * ratio);
                let w = if f < highest { f } else { highest } * step;
                let w2 = if f2 < highest { f2 } else { highest } * step;
                let ((cos, sin), (cos2, sin2)) = (cos_sin(w), cos_sin(w2));
                (b.cos[j], b.sin[j]) = (b.r[j] * cos, b.r[j] * sin);
                (b.cos2[j], b.sin2[j]) = (b.r2[j] * cos2, b.r2[j] * sin2);
                (b.speed[j], b.speed2[j]) = (sin * b.exc[j], 0.5 * sin2 * b.exc[j]);
            }
        }
    }

    /// Every block takes part again: call it when a force sets in.
    pub fn wake(&mut self) {
        self.blocks.iter_mut().for_each(|b| b.rests = false);
    }

    /// What [`Self::step`] leaves out, as it needn't be known every sample: measures the swing, mends broken modes, ends
    /// decays that ran out ([`flush`]), and unless the bank is `driven`, rests the blocks that fell silent.
    pub fn survey(&mut self, driven: bool) -> Survey {
        let mut energy = [0.0; LANES];
        let mut widest = [0.0f32; LANES];
        for b in &mut self.blocks[..self.used] {
            if b.rests {
                continue;
            }
            let mut most = [0.0f32; LANES];
            for j in 0..LANES {
                let whole = b.x[j].abs() + b.x2[j].abs() < BROKEN;
                let mend = |v: f32| if whole { flush(v) } else { 0.0 };
                let (x, y, x2, y2) = (mend(b.x[j]), mend(b.y[j]), mend(b.x2[j]), mend(b.y2[j]));
                (b.x[j], b.y[j], b.x2[j], b.y2[j]) = (x, y, x2, y2);
                energy[j] += (x.abs() + x2.abs()) * b.on[j];
                let (swing, swing2) = (x * x + y * y, x2 * x2 + y2 * y2);
                most[j] = if swing > swing2 { swing } else { swing2 };
                let swing = most[j] * b.on[j];
                widest[j] = if swing > widest[j] { swing } else { widest[j] };
            }
            if !driven && most.iter().all(|&swing| swing < REST) {
                b.rests = true;
                (b.x, b.y) = Default::default();
                (b.x2, b.y2) = Default::default();
            }
        }
        Survey {
            energy: energy.iter().sum(),
            widest: widest.iter().fold(0.0, |a, &b| a.max(b)),
        }
    }

    /// One sample: `force` acts at the contact point, `bridge` through the bridge; `twin` is the second polarization's
    /// share.
    #[inline]
    pub fn step(&mut self, force: f32, bridge: f32, twin: f32) -> Output {
        let bridge = bridge * 0.70;
        let mut pickup = [0.0; LANES];
        let mut contact = [0.0; LANES];
        for b in &mut self.blocks[..self.used] {
            if b.rests {
                continue;
            }
            for j in 0..LANES {
                let driven = mul_add(force, b.push[j], bridge * b.gain[j]);
                let (x, y, x2, y2) = (b.x[j], b.y[j], b.x2[j], b.y2[j]);
                b.x[j] = mul_add(b.cos[j], x, mul_add(-b.sin[j], y, driven));
                b.y[j] = mul_add(b.sin[j], x, b.cos[j] * y);
                b.x2[j] = mul_add(b.cos2[j], x2, mul_add(-b.sin2[j], y2, driven * twin));
                b.y2[j] = mul_add(b.sin2[j], x2, b.cos2[j] * y2);
                pickup[j] = mul_add(mul_add(twin, b.x2[j], b.x[j]), b.pickup[j], pickup[j]);
                let second = mul_add(b.y2[j], b.speed2[j], contact[j]);
                contact[j] = mul_add(b.y[j], b.speed[j], second);
            }
        }
        Output {
            pickup: pickup.iter().sum(),
            contact: contact.iter().sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rotations_match_the_library_functions() {
        for i in 0..=100_000 {
            let w = PI * i as f32 / 100_000.0;
            let (cos, sin) = cos_sin(w);
            assert!((cos - w.cos()).abs() < 3e-7, "cos {w}");
            assert!((sin - w.sin()).abs() < 3e-7, "sin {w}");
        }
        // 20 Hz at 192 kHz: within 0.01 cents.
        let w = std::f32::consts::TAU * 20.0 / 192_000.0;
        let (cos, sin) = cos_sin(w);
        assert!((sin.atan2(cos) / w - 1.0).abs() < 5e-6);
    }

    #[test]
    fn an_inactive_mode_is_silent_and_keeps_its_state() {
        let mode = Constants {
            active: true,
            freq: 440.0,
            freq2: 441.0,
            r: 0.999,
            r2: 0.999,
            exc: 1.0,
            pickup: 1.0,
            gain: 0.05,
        };
        let mut bank = Bank::default();
        bank.load(|_| mode);
        bank.tune(1.0, 20_000.0, 48_000.0);
        for _ in 0..100 {
            bank.step(0.5, 0.0, 0.6);
        }
        let held = bank.blocks[0].x[3];
        bank.load(|i| Constants {
            active: i != 3,
            ..mode
        });
        bank.tune(1.0, 20_000.0, 48_000.0);
        for _ in 0..100 {
            bank.step(0.5, 0.0, 0.6);
        }
        assert!((bank.blocks[0].x[3] / held - 1.0).abs() < 1e-4);
        bank.load(|i| Constants {
            active: i == 40,
            ..mode
        });
        bank.step(1.0, 1.0, 0.6);
        assert_eq!(bank.survey(true).energy, 0.0);
    }

    #[test]
    fn a_silent_block_rests_until_it_is_woken() {
        let mut bank = Bank::default();
        bank.load(|_| Constants {
            active: true,
            freq: 440.0,
            freq2: 441.0,
            r: 0.99,
            r2: 0.99,
            exc: 1.0,
            pickup: 1.0,
            gain: 0.05,
        });
        bank.tune(1.0, 20_000.0, 48_000.0);
        bank.step(1.0, 0.0, 0.6);
        assert!(bank.survey(false).energy > 0.0);
        for _ in 0..3000 {
            bank.step(0.0, 0.0, 0.6);
        }
        assert!(bank.survey(false).widest < REST);
        assert!(bank.blocks.iter().all(|b| b.rests));
        assert_eq!(bank.step(1.0, 0.0, 0.6).pickup, 0.0);
        bank.wake();
        assert!(bank.step(1.0, 0.0, 0.6).pickup > 0.0);
    }
}
