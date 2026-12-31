//! The preamp: a tube, tape, a transformer, diodes, a germanium transistor or a console channel.

use std::f32::consts::PI;
use std::f64;

use crate::pickup::Biquad;
use crate::{Preamp, flush};

/// One half of a curve: straight up to the knee, then bending over to the limit.
#[derive(Clone, Copy)]
struct Half {
    knee: f64,
    limit: f64,
}

impl Half {
    /// The curve's integral at |x|.
    fn area(self, x: f64) -> f64 {
        let Self { knee, limit } = self;
        let (over, room) = (x.abs() - knee, limit - knee);
        if over <= 0.0 {
            return 0.5 * x * x;
        }
        let u = over / room;
        let bend = u + (-2.0 * u).exp().ln_1p() - f64::consts::LN_2;
        0.5 * knee * knee + knee * over + room * room * bend
    }

    fn curve(self, x: f64) -> f64 {
        let (a, room) = (x.abs(), self.limit - self.knee);
        let y = if a <= self.knee {
            a
        } else {
            self.knee + room * ((a - self.knee) / room).tanh()
        };
        if x < 0.0 { -y } else { y }
    }
}

/// A curve with its own bend for either half of the wave. Taking the slope of its integral between two samples, not its
/// value, keeps the hard ones from aliasing.
#[derive(Clone, Copy, Default)]
struct Bend {
    before: f64,
}

impl Bend {
    fn process(&mut self, x: f32, up: Half, down: Half) -> f32 {
        let x = f64::from(x);
        let half = |v: f64| if v >= 0.0 { up } else { down };
        let step = x - self.before;
        let y = if step.abs() > 1.0e-4 {
            (half(x).area(x) - half(self.before).area(self.before)) / step
        } else {
            let middle = 0.5 * (x + self.before);
            half(middle).curve(middle)
        };
        self.before = x;
        y as f32
    }
}

const fn half(knee: f64, limit: f64) -> Half {
    Half { knee, limit }
}

#[derive(Clone, Copy, Default)]
struct Channel {
    sub: f32,
    low: f32,
    air: f32,
    bite: f32,
    sag: f32,
    first: Bend,
    second: Bend,
    warmth: Biquad,
    tone: f32,
    dc_x: f32,
    dc_y: f32,
}

/// What the knobs give.
#[derive(Clone, Copy)]
struct Tuning {
    kind: Preamp,
    drive: f32,
    level: f32,
    gain: f32,
    tone: f32,
    iron: f32,
    air: f32,
    sub: f32,
    bite: f32,
    sag_up: f32,
    sag_down: f32,
}

#[derive(Clone)]
pub struct PreampModel {
    fs: f32,
    tuning: Tuning,
    channels: [Channel; 2],
}

impl PreampModel {
    pub fn new(fs: f32) -> Self {
        let tuning = Tuning {
            kind: Preamp::Clean,
            drive: 0.0,
            level: 1.0,
            gain: 1.0,
            tone: 0.5,
            iron: 0.0,
            air: 0.0,
            sub: 0.0,
            bite: 0.0,
            sag_up: 0.0,
            sag_down: 0.0,
        };
        let mut preamp = Self {
            fs,
            tuning,
            channels: Default::default(),
        };
        preamp.configure(Preamp::Clean, 0.15, 0.6, 1.0);
        preamp
    }

    pub fn reset(&mut self) {
        for c in &mut self.channels {
            let mut warmth = c.warmth;
            warmth.reset();
            *c = Channel {
                warmth,
                ..Channel::default()
            };
        }
    }

    pub fn flush(&mut self) {
        for c in &mut self.channels {
            c.warmth.flush();
            for v in [&mut c.sub, &mut c.low, &mut c.air, &mut c.bite] {
                *v = flush(*v);
            }
            for v in [&mut c.sag, &mut c.tone, &mut c.dc_y] {
                *v = flush(*v);
            }
        }
    }

    /// `drive` and `tone` are 0..=1, `level` 0..=2.
    pub fn configure(&mut self, kind: Preamp, drive: f32, tone: f32, level: f32) {
        let fs = self.fs;
        let t = &mut self.tuning;
        t.kind = kind;
        t.drive = drive.clamp(0.0, 1.0);
        t.level = level.clamp(0.0, 2.0);
        // Up to +18 dB.
        t.gain = 1.0 + 7.0 * (t.drive * t.drive.sqrt());
        let tone = tone.clamp(0.0, 1.0);
        let w = 2.0 * PI * (1500.0 + 14_500.0 * (tone * tone)) / fs;
        t.tone = (w / (1.0 + w)).clamp(0.02, 0.98);
        let pole = |hz: f32| 1.0 - (-2.0 * PI * (hz / fs).min(0.45)).exp();
        t.iron = pole(170.0);
        t.air = pole(5200.0);
        t.sub = pole(if kind == Preamp::Germanium {
            90.0
        } else {
            25.0
        });
        t.bite = pole(1400.0);
        t.sag_up = pole(60.0);
        t.sag_down = pole(5.0);

        let (b, a) = match kind {
            // The tape head's bump, up to +3.5 dB at 68 Hz.
            Preamp::Tape if t.drive > 0.01 => {
                let w = 2.0 * PI * 68.0 / fs;
                let a = 10f32.powf((3.5 * t.drive) / 40.0);
                let alpha = w.sin() / (2.0 * 1.3);
                (
                    [1.0 + alpha * a, -2.0 * w.cos(), 1.0 - alpha * a],
                    [1.0 + alpha / a, -2.0 * w.cos(), 1.0 - alpha / a],
                )
            }
            // The tube's warmth, a shelf of up to +2.5 dB below 110 Hz.
            Preamp::Tube if t.drive > 0.01 => {
                let w = 2.0 * PI * 110.0 / fs;
                let a = 10f32.powf((2.5 * t.drive) / 40.0);
                let (cos, alpha) = (w.cos(), w.sin() / (2.0 * 0.707));
                let slope = 2.0 * a.sqrt() * alpha;
                let (up, down) = (a + 1.0, a - 1.0);
                (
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
                )
            }
            _ => ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        };
        for c in &mut self.channels {
            c.warmth.set(b, a);
        }
    }

    #[inline]
    pub fn process(&mut self, [left, right]: [f32; 2]) -> [f32; 2] {
        let t = &self.tuning;
        if t.kind == Preamp::Clean || t.drive <= 0.001 {
            return [left * t.level, right * t.level];
        }
        let out = t.level * (1.0 / t.gain.sqrt());
        let [a, b] = &mut self.channels;
        [t.channel(a, left) * out, t.channel(b, right) * out]
    }
}

impl Tuning {
    fn channel(&self, c: &mut Channel, x: f32) -> f32 {
        let (gain, drive) = (self.gain, self.drive);
        let follow = |state: &mut f32, x: f32, k: f32| *state += k * (x - *state);
        follow(&mut c.sub, x, self.sub);
        let bent = match self.kind {
            Preamp::Clean => x,
            Preamp::Tube => {
                let bias = 0.40 * drive;
                (c.warmth.process(x) * gain + bias).tanh() - bias.tanh()
            }
            Preamp::Tape => {
                let x = c.warmth.process(x) * gain;
                x / (1.0 + x * x).sqrt()
            }
            Preamp::Transformer => {
                // The core fills up with slow swings long before fast ones; the winding rings a little at the top.
                follow(&mut c.low, x, self.iron);
                let iron =
                    (c.first).process(c.low * gain * 1.9, half(0.15, 0.80), half(0.15, 0.72));
                let all = iron * 1.15 + (x - c.low) * gain * 0.8;
                let y = c.second.process(all, half(0.55, 1.15), half(0.55, 1.15));
                follow(&mut c.air, y, self.air);
                y + 0.35 * drive * (y - c.air)
            }
            Preamp::Diodes => {
                // The bass out first, so that chords stay readable.
                follow(&mut c.bite, x, self.bite);
                let x = (x - 0.8 * c.sub + 0.5 * drive * (x - c.bite)) * gain * 1.8;
                1.25 * c.first.process(x, half(0.34, 0.62), half(0.34, 0.62))
            }
            Preamp::Germanium => {
                // Loud notes push the transistor off its middle; small sounds starve until it is back.
                let size = x.abs() * gain;
                let k = if size > c.sag {
                    self.sag_up
                } else {
                    self.sag_down
                };
                follow(&mut c.sag, size, k);
                let off = (0.10 + 0.42 * c.sag).min(0.85) * drive;
                let x = (x - 0.5 * c.sub) * gain * 1.7 - off;
                1.15 * c.first.process(x, half(0.12, 0.95), half(0.05, 0.42))
            }
            Preamp::Console => {
                follow(&mut c.bite, x, self.bite);
                let x = (x + 0.45 * drive * (x - c.bite)) * gain * 1.1;
                c.first.process(x, half(0.62, 0.90), half(0.55, 0.82))
            }
        };
        follow(&mut c.tone, bent, self.tone);
        let y = c.tone - c.dc_x + 0.995 * c.dc_y;
        (c.dc_x, c.dc_y) = (c.tone, y);
        y
    }
}
