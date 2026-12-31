//! The body the strings sound through: a few allpasses for the plate's dispersion, then its broad resonances.

use std::f32::consts::PI;

use crate::pickup::Biquad;
use crate::{Body, flush};

#[derive(Clone)]
struct Allpass {
    buffer: Vec<f32>,
    at: usize,
    gain: f32,
}

impl Allpass {
    fn new(frames: usize) -> Self {
        Self {
            buffer: vec![0.0; frames.max(2)],
            at: 0,
            gain: 0.35,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let slot = &mut self.buffer[self.at];
        let y = -self.gain * x + *slot;
        *slot = flush(x + self.gain * y);
        self.at += 1;
        if self.at == self.buffer.len() {
            self.at = 0;
        }
        y
    }
}

#[derive(Clone, Copy)]
enum Band {
    Peak,
    LowShelf,
    HighShelf,
}

/// Sets `filter` to `band` at `hz` with quality `q` and `db` of gain.
fn set_band(filter: &mut Biquad, band: Band, hz: f32, q: f32, db: f32, fs: f32) {
    let w = 2.0 * PI * hz.clamp(20.0, (f64::from(fs) * 0.45) as f32) / fs;
    let (cos, alpha) = (w.cos(), w.sin() / (2.0 * q.max(0.1)));
    let a = 10f32.powf(db / 40.0);
    let slope = 2.0 * a.sqrt() * alpha;
    let (up, down) = (a + 1.0, a - 1.0);
    match band {
        Band::Peak => filter.set(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        ),
        Band::LowShelf => filter.set(
            [
                a * (up - down * cos + slope),
                2.0 * a * (down - up * cos),
                a * (up - down * cos - slope),
            ],
            [
                up + down * cos + slope,
                -2.0 * (down + up * cos),
                up + down * cos - slope,
            ],
        ),
        // Not the textbook shelf, whose last b has `+ down * cos`: TopModel's cut also lifts what is below it, by some
        // 5 dB, and its presets are voiced with that.
        Band::HighShelf => filter.set(
            [
                a * (up + down * cos + slope),
                -2.0 * a * (down + up * cos),
                a * (up - down * cos - slope),
            ],
            [
                up - down * cos + slope,
                2.0 * (down - up * cos),
                up - down * cos - slope,
            ],
        ),
    }
}

/// A body's resonances: the band, Hz, quality (a peak's is over the resonance knob's) and dB; and its level.
type Resonances = (&'static [(Band, f32, f32, f32)], f32);

/// The bands from this on stay where they are, whatever the size.
const CELLO_FIXED: usize = 3;

fn resonances(body: Body, size: f32) -> Resonances {
    use Band::{HighShelf, LowShelf, Peak};
    match body {
        Body::Off => (&[], 1.0),
        Body::Guitar => (
            &[
                (Peak, 102.0, 1.5, 6.8),
                (Peak, 208.0, 1.3, 5.8),
                (Peak, 315.0, 1.2, 4.0),
                (Peak, 2800.0, 1.0, 3.2),
            ],
            0.72,
        ),
        Body::Soundboard => (
            &[
                (Peak, 75.0, 1.5, 6.5),
                (Peak, 145.0, 1.3, 5.5),
                (Peak, 340.0, 1.2, 3.5),
                (Peak, 1800.0, 1.1, 2.5),
                (HighShelf, 3400.0, 0.707, -4.5),
            ],
            0.78,
        ),
        Body::Violin if size >= 1.25 => (
            &[
                (Peak, 105.0, 1.4, 6.0),
                (Peak, 165.0, 1.3, 5.5),
                (Peak, 230.0, 1.2, 4.5),
                (Peak, 2800.0, 1.3, 5.5),
                (HighShelf, 6800.0, 0.707, -3.5),
            ],
            0.72,
        ),
        Body::Violin => (
            &[
                (Peak, 280.0, 1.3, 5.5),
                (Peak, 440.0, 1.2, 5.0),
                (Peak, 550.0, 1.2, 4.0),
                (Peak, 3200.0, 1.4, 5.0),
                (HighShelf, 7500.0, 0.707, -4.0),
            ],
            0.72,
        ),
        Body::Tonebar => (
            &[
                (Peak, 180.0, 1.3, 4.5),
                (Peak, 400.0, 1.3, 4.5),
                (Peak, 1800.0, 1.1, 2.0),
                (HighShelf, 2800.0, 0.707, -6.5),
            ],
            0.72,
        ),
        Body::DrumShell => (
            &[
                (Peak, 160.0, 1.5, 5.5),
                (Peak, 320.0, 1.3, 4.0),
                (Peak, 800.0, 1.0, 3.0),
            ],
            0.60,
        ),
        Body::ReedBar => (
            &[
                (Peak, 220.0, 1.3, 4.5),
                (Peak, 540.0, 1.3, 6.0),
                (Peak, 2100.0, 1.2, 5.0),
                (HighShelf, 4800.0, 0.707, -5.0),
            ],
            0.68,
        ),
        Body::Harp => (
            &[
                (Peak, 150.0, 1.3, 7.0),
                (Peak, 320.0, 1.4, 5.0),
                (Peak, 620.0, 1.3, 3.0),
                (HighShelf, 3200.0, 0.707, -6.5),
            ],
            0.75,
        ),
        Body::Marimba => (
            &[
                (LowShelf, 140.0, 0.707, -8.0),
                (Peak, 480.0, 1.5, 6.5),
                (Peak, 720.0, 1.4, 5.5),
                (HighShelf, 2800.0, 0.707, -15.0),
            ],
            0.70,
        ),
        Body::SteelDrum => (
            &[
                (Peak, 260.0, 1.4, 4.5),
                (Peak, 650.0, 1.3, 4.5),
                (Peak, 1400.0, 1.2, 4.0),
                (Peak, 4800.0, 1.2, 5.0),
            ],
            0.65,
        ),
    }
}

/// One side of the body.
#[derive(Clone)]
pub struct BodyModel {
    fs: f32,
    body: Body,
    mix: f32,
    level: f32,
    filters: [Biquad; 5],
    used: usize,
    plate: [Allpass; 4],
}

impl BodyModel {
    pub fn new(fs: f32) -> Self {
        // Prime lengths at 44.1 kHz.
        let frames = |n: f64| Allpass::new((n * (f64::from(fs) / 44_100.0)) as usize);
        Self {
            fs,
            body: Body::Off,
            mix: 0.7,
            level: 1.0,
            filters: Default::default(),
            used: 0,
            plate: [79.0, 139.0, 239.0, 379.0].map(frames),
        }
    }

    pub fn reset(&mut self) {
        self.filters.iter_mut().for_each(Biquad::reset);
        for plate in &mut self.plate {
            plate.buffer.fill(0.0);
            plate.at = 0;
        }
    }

    pub fn flush(&mut self) {
        self.filters.iter_mut().for_each(Biquad::flush);
    }

    pub fn configure(&mut self, body: Body, size: f32, resonance: f32, mix: f32) {
        self.body = body;
        self.mix = mix.clamp(0.0, 1.0);
        let size = size.clamp(0.5, 2.0);
        let resonance = resonance.clamp(0.1, 1.0);
        let diffusion = (0.20 + 0.38 * resonance).clamp(0.15, 0.60);
        for (plate, share) in self.plate.iter_mut().zip([1.0, 0.92, 0.85, 0.78]) {
            plate.gain = diffusion * share;
        }
        let (bands, level) = resonances(body, size);
        self.level = level;
        self.used = bands.len();
        let (quality, strength) = (1.0 + 1.4 * resonance, 0.5 + 0.5 * resonance);
        for (i, (filter, &(band, hz, q, db))) in self.filters.iter_mut().zip(bands).enumerate() {
            // The bridge's formant and the air above it, and the soundboard's damping, do not scale with the size.
            let fixed = match body {
                Body::Violin => i >= CELLO_FIXED,
                Body::Soundboard => i == 4,
                _ => false,
            };
            let hz = if fixed { hz } else { hz * (1.0 / size) };
            // The steel barrel's ping keeps its own quality.
            let own = matches!((body, i), (Body::SteelDrum, 3));
            let q = match band {
                Band::Peak if !own => quality * q,
                _ => q,
            };
            set_band(filter, band, hz, q, db * strength, self.fs);
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.body == Body::Off || self.mix <= 0.001 {
            return x;
        }
        let diffused = self.plate.iter_mut().fold(x, |x, plate| plate.process(x));
        let driven = 0.58 * x + 0.42 * diffused;
        let filters = &mut self.filters[..self.used];
        let wood = filters.iter_mut().fold(driven, |x, f| f.process(x));
        (1.0 - self.mix) * x + self.mix * (wood * self.level)
    }
}
