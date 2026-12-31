//! What is behind the strings: the passive tone circuit, the two cuts and a DC blocker (Noteahead's `SvfFilter`,
//! `CascadedSvf` and `DcBlocker`).

use std::f64::consts::{PI, SQRT_2};

fn flush(x: f64) -> f64 {
    if x.abs() < 1e-15 { 0.0 } else { x }
}

/// A two-pole state variable filter's low and high output.
#[derive(Clone, Copy, Default)]
struct Svf {
    g: f64,
    k: f64,
    scale: f64,
    s1: f64,
    s2: f64,
}

impl Svf {
    fn tune(&mut self, hz: f64, k: f64, fs: f64) {
        self.g = (PI * hz.min(0.49 * fs) / fs).tan();
        self.k = k;
        self.scale = 1.0 / (1.0 + self.g * (self.g + k));
    }

    fn process(&mut self, x: f64) -> (f64, f64) {
        let high = (x - (self.g + self.k) * self.s1 - self.s2) * self.scale;
        let v = self.g * high;
        let band = v + self.s1;
        self.s1 = flush(v + band);
        let v = self.g * band;
        let low = v + self.s2;
        self.s2 = flush(v + low);
        (low, high)
    }
}

/// The pickups' resonance, which the tone knob moves.
#[derive(Clone, Default)]
pub struct Tone(Svf);

impl Tone {
    /// `tone` 0 (rolled off) ..= 1 (open): 1 kHz at a Q of 0.5 up to 4.3 kHz at 2.8.
    pub fn set(&mut self, tone: f64, fs: f64) {
        let hz = 1000.0 * 4.3f64.powf(tone);
        let q = 0.5 + 2.3 * tone * tone;
        self.0.tune(hz.min(0.45 * fs), 1.0 / q, fs);
    }

    pub fn process(&mut self, x: f64) -> f64 {
        self.0.process(x).0
    }

    pub fn reset(&mut self) {
        (self.0.s1, self.0.s2) = (0.0, 0.0);
    }
}

/// A four-pole cut over 20 Hz ..= 20 kHz. At its open end it hands the sound straight through, blending over a narrow
/// range so that a sweep never steps; it runs there too, to have its state right when the sweep comes back.
#[derive(Clone)]
pub struct Cut {
    high: bool,
    stages: [Svf; 2],
    share: f64,
}

impl Cut {
    pub fn low() -> Self {
        Self {
            high: false,
            stages: Default::default(),
            share: 0.0,
        }
    }

    pub fn high() -> Self {
        Self {
            high: true,
            ..Self::low()
        }
    }

    /// `position` 0..=1 over its range, by octaves.
    pub fn set(&mut self, position: f64, fs: f64) {
        let hz = 20.0 * (20_000f64.min(0.49 * fs) / 20.0).powf(position);
        for s in &mut self.stages {
            s.tune(hz, 2.0, fs);
        }
        let from_open = if self.high { 1.0 - position } else { position };
        self.share = ((from_open - 0.001) / 0.009).clamp(0.0, 1.0);
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let out = self.stages.iter_mut().fold(x, |x, s| {
            let (low, high) = s.process(x);
            if self.high { low } else { high }
        });
        x + (out - x) * self.share
    }

    pub fn reset(&mut self) {
        for s in &mut self.stages {
            (s.s1, s.s2) = (0.0, 0.0);
        }
    }
}

/// A one-pole high pass at 5 Hz.
#[derive(Clone)]
pub struct DcBlocker {
    k: f64,
    x: f64,
    y: f64,
}

impl DcBlocker {
    pub fn new(fs: f64) -> Self {
        let k = (-2.0 * PI * 5.0 / fs).exp();
        Self { k, x: 0.0, y: 0.0 }
    }

    pub fn process(&mut self, x: f64) -> f64 {
        self.y = flush(x - self.x + self.k * self.y);
        self.x = x;
        self.y
    }

    pub fn reset(&mut self) {
        (self.x, self.y) = (0.0, 0.0);
    }
}

/// The share of a centred sound each side gets.
pub const CENTRE: f64 = SQRT_2 / 2.0;
