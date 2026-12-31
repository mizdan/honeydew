//! The amp's stages, each run over a block at a time so that what has no memory runs in SIMD lanes.

use std::sync::OnceLock;

use crate::filters::{Crossover, DcBlocker, Follower, OnePole, decay, from_db, mul_add, tanh};

/// The most samples in a block.
pub const BLOCK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clipper {
    Soft,
    Medium,
    Hard,
    Asymmetric,
    ClassA,
    Triode,
}

impl Clipper {
    fn process(self, x: &mut [f32], drive: f32) {
        match self {
            Self::Soft => x.iter_mut().for_each(|x| *x = tanh(*x * drive)),
            Self::Medium => {
                (x.iter_mut()).for_each(|x| *x = (*x * drive).atan() * std::f32::consts::FRAC_2_PI);
            }
            Self::Hard => (x.iter_mut()).for_each(|x| *x = (*x * drive).clamp(-1.0, 1.0)),
            Self::Asymmetric => {
                for x in x {
                    let d = *x * drive;
                    let soft = tanh(d);
                    let below = 0.7 * soft + 0.3 * (d / (1.0 + d.abs()));
                    *x = if d >= 0.0 { soft } else { below };
                }
            }
            Self::ClassA => {
                for x in x {
                    let d = *x * drive;
                    // Past full scale it folds back a little.
                    let fold = (2.0 - d.abs()).clamp(0.0, 1.0);
                    *x = tanh(d) * (0.7 + 0.3 * fold);
                }
            }
            Self::Triode => {
                let curve = curve();
                x.iter_mut().for_each(|x| *x = curve.at(*x * drive));
            }
        }
    }
}

/// A 12AX7 triode's curve by Koren's formula, over ±10.
struct Curve {
    points: [f32; Self::POINTS],
    low: f32,
    high: f32,
}

impl Curve {
    const POINTS: usize = 256;

    fn new() -> Self {
        const MU: f64 = 100.0;
        const KP: f64 = 600.0;
        const KVB: f64 = 300.0;
        const EX: f64 = 1.4;
        const PLATE: f64 = 250.0;
        let current: [f64; Self::POINTS] = std::array::from_fn(|i| {
            let grid = (i as f64 / (Self::POINTS - 1) as f64 * 20.0 - 10.0) * 4.0;
            let inner = KP * (1.0 / MU + grid / (PLATE * PLATE + KVB).sqrt());
            (inner.min(80.0).exp().ln_1p() * PLATE / KP).powf(EX)
        });
        let least = current.iter().copied().fold(f64::INFINITY, f64::min);
        let most = current.iter().copied().fold(0.0, f64::max);
        let mut curve = Self {
            points: current.map(|i| (2.0 * (i - least) / (most - least) - 1.0) as f32),
            low: f32::MIN,
            high: f32::MAX,
        };
        // Silence stays silence.
        let idle = curve.at(0.0);
        curve.points.iter_mut().for_each(|p| *p -= idle);
        (curve.low, curve.high) = (-1.0 - idle, 1.0 - idle);
        curve
    }

    #[inline]
    fn at(&self, x: f32) -> f32 {
        let place = (x.clamp(-10.0, 10.0) + 10.0) / 20.0 * (Self::POINTS - 1) as f32;
        let i = (place as usize).min(Self::POINTS - 2);
        let t = place - i as f32;
        let p = |i: usize| self.points[i.min(Self::POINTS - 1)];
        let [p0, p1, p2, p3] = [p(i.saturating_sub(1)), p(i), p(i + 1), p(i + 2)];
        let a = 1.5 * (p1 - p2) + 0.5 * (p3 - p0);
        let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
        let c = 0.5 * (p2 - p0);
        mul_add(mul_add(mul_add(a, t, b), t, c), t, p1).clamp(self.low, self.high)
    }
}

/// Works the triode out, for [`crate::engine::Engine::new`]: not on the audio thread.
pub fn prepare() {
    curve();
}

fn curve() -> &'static Curve {
    static CURVE: OnceLock<Curve> = OnceLock::new();
    CURVE.get_or_init(Curve::new)
}

/// A tube stage: a lopsided soft clip, the plate's low-pass, the clipper.
#[derive(Clone, Copy)]
pub struct Preamp {
    clipper: Clipper,
    gain: f32,
    bias: f32,
    plate: OnePole,
    dc: DcBlocker,
}

impl Preamp {
    pub fn new(rate: f32) -> Self {
        Self {
            clipper: Clipper::Soft,
            gain: 1.0,
            bias: 0.0,
            plate: OnePole {
                share: 1.0 - (-std::f32::consts::TAU * 10_000.0 / rate).exp(),
                y: 0.0,
            },
            dc: DcBlocker::new(15.0, rate),
        }
    }

    pub fn set(&mut self, clipper: Clipper, gain: f32, bias: f32) {
        (self.clipper, self.gain, self.bias) = (clipper, gain, bias);
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let (drive, bias) = (1.0 + 1.8 * self.gain, self.bias);
        let (rest, level) = (tanh(bias), bias.cosh().powi(2).min(4.0));
        for x in x.iter_mut() {
            *x = (tanh(mul_add(drive, *x, bias)) - rest) * level;
        }
        x.iter_mut().for_each(|x| *x = self.plate.process(*x));
        self.clipper.process(x, 1.0 + 0.3 * self.gain);
        x.iter_mut().for_each(|x| *x = self.dc.process(*x));
    }

    pub fn reset(&mut self) {
        self.plate.y = 0.0;
        self.dc.reset();
    }
}

/// Opens at the threshold and closes 6 dB below it, once the hold has run out.
#[derive(Clone, Copy)]
pub struct Gate {
    rate: f32,
    /// None: always open.
    open_at: Option<f32>,
    hold: u32,
    fall: f32,
    rise: f32,
    level: Follower,
    open: bool,
    held: u32,
    gain: f32,
}

/// Where a closing gate goes from its fade to silence.
const SHUT: f32 = 3.162e-5;

impl Gate {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            open_at: None,
            hold: 0,
            fall: 0.0,
            rise: 1.0 - decay(1.0, rate),
            level: Follower::new(0.1, 10.0, rate),
            open: false,
            held: 0,
            gain: 0.0,
        }
    }

    pub fn set(&mut self, threshold_db: Option<f32>, hold_ms: f32, release_ms: f32) {
        self.open_at = threshold_db.map(from_db);
        self.hold = (hold_ms * 0.001 * self.rate) as u32;
        self.fall = SHUT.powf(1.0 / (release_ms * 0.001 * self.rate));
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let Some(open_at) = self.open_at else { return };
        let close_at = open_at * 0.501_187;
        for x in x {
            let level = self.level.process(*x);
            if level > if self.open { close_at } else { open_at } {
                (self.open, self.held) = (true, self.hold);
            } else if self.held > 0 {
                self.held -= 1;
            } else {
                self.open = false;
            }
            if self.open {
                self.gain += self.rise * (1.0 - self.gain);
            } else {
                self.gain *= self.fall;
                if self.gain <= SHUT {
                    self.gain = 0.0;
                }
            }
            *x *= self.gain;
        }
    }

    pub fn reset(&mut self) {
        (self.open, self.held, self.gain) = (false, 0, 0.0);
        self.level.level = 0.0;
    }
}

#[derive(Clone, Copy)]
pub struct Compressor {
    rate: f32,
    threshold: f32,
    /// The gain's power of how far the level is over: 0 leaves it alone.
    slope: f32,
    makeup: f32,
    level: Follower,
}

impl Compressor {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            threshold: 1.0,
            slope: 0.0,
            makeup: 1.0,
            level: Follower::default(),
        }
    }

    pub fn set(&mut self, threshold_db: f32, ratio: f32, makeup_db: f32, up_ms: f32, down_ms: f32) {
        self.threshold = from_db(threshold_db);
        self.slope = 1.0 / ratio - 1.0;
        self.makeup = from_db(makeup_db);
        self.level.up = decay(up_ms, self.rate);
        self.level.down = decay(down_ms, self.rate);
    }

    /// `step`: the samples that share a gain, as the power is dear and the level smooth.
    pub fn process(&mut self, x: &mut [f32], step: usize) {
        for x in x.chunks_mut(step) {
            x.iter().for_each(|&x| _ = self.level.process(x));
            let over = self.level.level / self.threshold;
            let gain = if over > 1.0 && self.slope < 0.0 {
                self.makeup * over.powf(self.slope)
            } else {
                self.makeup
            };
            x.iter_mut().for_each(|x| *x *= gain);
        }
    }

    pub fn reset(&mut self) {
        self.level.level = 0.0;
    }
}

/// The amps the tone controls are after, and how loud each is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Modern,
    British,
    American,
    Flat,
}

/// Bass, middle and treble (1 is flat), then a shelf for the presence.
#[derive(Clone, Copy)]
pub struct Tone {
    rate: f32,
    gains: [f32; 3],
    shelf: f32,
    level: f32,
    dc: OnePole,
    low: OnePole,
    high: OnePole,
    presence: OnePole,
}

impl Tone {
    pub fn new(rate: f32) -> Self {
        let mut tone = Self {
            rate,
            gains: [1.0; 3],
            shelf: 1.0,
            level: 1.0,
            dc: OnePole::default(),
            low: OnePole::default(),
            high: OnePole::default(),
            presence: OnePole::default(),
        };
        tone.set(Model::Flat, [1.0; 3], 1.0);
        tone
    }

    pub fn set(&mut self, model: Model, gains: [f32; 3], presence: f32) {
        let share = |hz: f32| {
            let w = std::f32::consts::TAU * hz / self.rate;
            w / (1.0 + w)
        };
        let ([low, high, top], level) = match model {
            Model::Modern => ([120.0, 2200.0, 6000.0], 0.95),
            Model::British => ([100.0, 2000.0, 5000.0], 1.05),
            Model::American => ([80.0, 1800.0, 4000.0], 0.97),
            Model::Flat => ([100.0, 2000.0, 5000.0], 1.0),
        };
        self.dc.share = share(20.0);
        self.low.share = share(low);
        self.high.share = share(high);
        self.presence.share = share(top);
        self.gains = gains.map(|g| g.max(0.001));
        self.shelf = from_db((presence - 1.0) * 6.0);
        // Room for the stages after it.
        self.level = level * 0.7;
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let [bass, mid, treble] = self.gains;
        for x in x {
            let clean = *x - self.dc.process(*x);
            let low = self.low.process(clean);
            let below = self.high.process(clean);
            let y = bass * low + mid * (below - low) + treble * (clean - below);
            let under = self.presence.process(y);
            *x = mul_add(y - under, self.shelf, under) * self.level;
        }
    }

    pub fn reset(&mut self) {
        for pole in [
            &mut self.dc,
            &mut self.low,
            &mut self.high,
            &mut self.presence,
        ] {
            pole.y = 0.0;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    A,
    AB,
    B,
}

/// The power amp: the louder it plays, the lower its supply sags.
#[derive(Clone, Copy)]
pub struct Power {
    class: Class,
    drive: f32,
    sag: f32,
    level: Follower,
    dc: DcBlocker,
}

impl Power {
    pub fn new(rate: f32) -> Self {
        Self {
            class: Class::A,
            drive: 0.0,
            sag: 0.0,
            level: Follower::new(10.0, 120.0, rate),
            dc: DcBlocker::new(10.0, rate),
        }
    }

    pub fn set(&mut self, class: Class, drive: f32, sag: f32) {
        (self.class, self.drive, self.sag) = (class, drive, sag);
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let gain = 1.0 + 3.0 * self.drive;
        let mut ceilings = [0.0; BLOCK];
        let ceilings = &mut ceilings[..x.len()];
        for (x, ceiling) in x.iter_mut().zip(ceilings.iter_mut()) {
            *x *= gain;
            *ceiling = (1.0 - 0.5 * self.sag * self.level.process(*x)).max(0.1);
        }
        let shaped = x.iter_mut().zip(ceilings.iter());
        if self.class == Class::A {
            for (x, &ceiling) in shaped {
                let d = if *x >= 0.0 { *x } else { *x * 0.8 };
                *x = tanh(d / ceiling) * ceiling;
            }
        } else {
            // The dead zone where one half of the push-pull hands over to the other.
            let zone = if self.class == Class::AB {
                0.1f32
            } else {
                0.25
            }
            .powi(2);
            for (x, &ceiling) in shaped {
                let square = *x * *x;
                *x = tanh(*x * square / (zone + square) / ceiling) * ceiling;
            }
        }
        x.iter_mut().for_each(|x| *x = self.dc.process(*x));
    }

    pub fn reset(&mut self) {
        self.level.level = 0.0;
        self.dc.reset();
    }
}

/// Soft saturation of the lows, the middle and the highs, each on its own.
#[derive(Clone, Copy)]
pub struct Saturator {
    rate: f32,
    drives: [f32; 3],
    levels: [f32; 3],
    /// Low, the rest; middle, high; and the low band's way through the second split, to stay in phase.
    split: [Crossover; 6],
    follow: [Follower; 3],
    dc: [DcBlocker; 3],
}

impl Saturator {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            drives: [0.0; 3],
            levels: [1.0; 3],
            split: [Crossover::default(); 6],
            follow: [Follower::new(1.0, 50.0, rate); 3],
            dc: [DcBlocker::new(15.0, rate); 3],
        }
    }

    pub fn set(&mut self, drives: [f32; 3], levels: [f32; 3], low_hz: f32, high_hz: f32) {
        (self.drives, self.levels) = (drives.map(|d| 1.0 + 9.0 * d), levels);
        for (i, split) in self.split.iter_mut().enumerate() {
            let hz = if i < 2 { low_hz } else { high_hz };
            split.tune(hz, self.rate, i % 2 == 1);
        }
    }

    pub fn process(&mut self, x: &mut [f32]) {
        let [low_lp, low_hp, high_lp, high_hp, same_lp, same_hp] = &mut self.split;
        for x in x {
            let (low, rest) = (low_lp.process(*x), low_hp.process(*x));
            let bands = [
                same_lp.process(low) + same_hp.process(low),
                high_lp.process(rest),
                high_hp.process(rest),
            ];
            *x = 0.0;
            for (k, band) in bands.into_iter().enumerate() {
                let level = self.follow[k].process(band);
                let level = if level > 0.0001 { level } else { 0.0 };
                let d = band / (1.0 + level) * self.drives[k];
                let y = d / (1.0 + d.abs()) * (1.0 + 0.5 * level);
                *x += self.dc[k].process(y) * self.levels[k];
            }
        }
    }

    pub fn reset(&mut self) {
        self.split.iter_mut().for_each(Crossover::reset);
        self.follow.iter_mut().for_each(|f| f.level = 0.0);
        self.dc.iter_mut().for_each(DcBlocker::reset);
    }
}

pub const BANDS: usize = 16;
pub const BAND_HZ: [f64; BANDS] = [
    25.0, 40.0, 63.0, 100.0, 160.0, 250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0,
    10_000.0, 16_000.0, 20_000.0,
];

/// Sixteen bells in a row. In f64: the lowest are too near DC for f32.
#[derive(Clone, Copy, Default)]
pub struct Eq {
    gains: [f32; BANDS],
    /// b0, b1 (a1 is b1), b2, a2.
    c: [[f64; 4]; BANDS],
    s: [[f64; 2]; BANDS],
}

impl Eq {
    pub fn set(&mut self, gains: [f32; BANDS], rate: f32) {
        for (k, &db) in gains.iter().enumerate() {
            if db == self.gains[k] {
                continue;
            }
            if db == 0.0 {
                self.s[k] = [0.0; 2];
            }
            let a = 10f64.powf(f64::from(db) / 40.0);
            let rate = f64::from(rate);
            let w = std::f64::consts::TAU * BAND_HZ[k].min(rate * 0.45) / rate;
            let octaves = 10.0 / BANDS as f64;
            let alpha = w.sin() * (std::f64::consts::LN_2 / 2.0 * octaves * w / w.sin()).sinh();
            let a0 = 1.0 + alpha / a;
            self.c[k] = [
                (1.0 + alpha * a) / a0,
                -2.0 * w.cos() / a0,
                (1.0 - alpha * a) / a0,
                (1.0 - alpha / a) / a0,
            ];
        }
        self.gains = gains;
    }

    pub fn process(&mut self, x: &mut [f32]) {
        for ((&db, &[b0, b1, b2, a2]), s) in self.gains.iter().zip(&self.c).zip(&mut self.s) {
            if db == 0.0 {
                continue;
            }
            let [mut s1, mut s2] = *s;
            for x in x.iter_mut() {
                let v = f64::from(*x);
                let y = b0 * v + s1;
                s1 = b1 * (v - y) + s2;
                s2 = b2 * v - a2 * y;
                *x = y as f32;
            }
            *s = [s1, s2];
        }
    }

    pub fn reset(&mut self) {
        self.s = [[0.0; 2]; BANDS];
    }
}
