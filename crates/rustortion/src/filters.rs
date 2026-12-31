//! The small filters the stages are made of, and the maths they share.

use std::f32::consts::PI;

/// `a * b + c`, fused only where that is one instruction.
#[inline(always)]
pub fn mul_add(a: f32, b: f32, c: f32) -> f32 {
    if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
        a.mul_add(b, c)
    } else {
        a * b + c
    }
}

/// tanh within 0.0002, without a branch or a call, so that a loop of it runs in SIMD lanes.
#[inline(always)]
pub fn tanh(x: f32) -> f32 {
    let x = x.clamp(-4.97, 4.97);
    let y = x * x;
    let top = x * mul_add(mul_add(y + 378.0, y, 17_325.0), y, 135_135.0);
    let bottom = mul_add(mul_add(mul_add(28.0, y, 3150.0), y, 62_370.0), y, 135_135.0);
    top / bottom
}

pub fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// What is left after a sample of a decay with the time constant `ms`.
pub fn decay(ms: f32, rate: f32) -> f32 {
    (-1.0 / (rate * 0.001 * ms)).exp()
}

/// Takes the DC out of a signal.
#[derive(Clone, Copy, Default)]
pub struct DcBlocker {
    keep: f32,
    x: f32,
    y: f32,
}

impl DcBlocker {
    pub fn new(hz: f32, rate: f32) -> Self {
        Self {
            keep: (-2.0 * PI * hz / rate).exp(),
            ..Self::default()
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.y = mul_add(self.keep, self.y, x - self.x);
        self.x = x;
        self.y
    }

    pub fn reset(&mut self) {
        (self.x, self.y) = (0.0, 0.0);
    }
}

/// A one-pole low-pass that moves `share` of the way to its input a sample.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    pub share: f32,
    pub y: f32,
}

impl OnePole {
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.y = mul_add(self.share, x - self.y, self.y);
        self.y
    }
}

/// How loud a signal is: quick up, slow down.
#[derive(Clone, Copy, Default)]
pub struct Follower {
    pub up: f32,
    pub down: f32,
    pub level: f32,
}

impl Follower {
    pub fn new(up_ms: f32, down_ms: f32, rate: f32) -> Self {
        Self {
            up: decay(up_ms, rate),
            down: decay(down_ms, rate),
            level: 0.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let x = x.abs();
        let keep = if x > self.level { self.up } else { self.down };
        self.level = mul_add(keep, self.level, (1.0 - keep) * x);
        self.level
    }
}

/// The input's cuts: a first-order section whose −3 dB lands on the cutoff.
#[derive(Clone, Copy, Default)]
pub struct Cut {
    share: f32,
    state: f32,
}

impl Cut {
    pub fn tune(&mut self, hz: f32, rate: f32) {
        let g = (PI * hz.clamp(0.1, 0.49 * rate) / rate).tan();
        self.share = g / (1.0 + g);
    }

    #[inline]
    pub fn low_pass(&mut self, x: f32) -> f32 {
        let v = (x - self.state) * self.share;
        let y = v + self.state;
        self.state = y + v;
        y
    }

    #[inline]
    pub fn high_pass(&mut self, x: f32) -> f32 {
        x - self.low_pass(x)
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }
}

/// Two equal Butterworth sections: half of a crossover whose bands add up flat.
#[derive(Clone, Copy, Default)]
pub struct Crossover {
    /// b0, b1 (b2 is b0), a1, a2.
    c: [f32; 4],
    /// x1, x2, y1, y2 of each section.
    s: [[f32; 4]; 2],
}

impl Crossover {
    pub fn tune(&mut self, hz: f32, rate: f32, high: bool) {
        let (sin, cos) = (2.0 * PI * hz / rate).sin_cos();
        let alpha = sin * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + alpha;
        let b1 = if high { -(1.0 + cos) } else { 1.0 - cos };
        self.c = [
            b1.abs() / 2.0 / a0,
            b1 / a0,
            -2.0 * cos / a0,
            (1.0 - alpha) / a0,
        ];
    }

    #[inline]
    pub fn process(&mut self, mut x: f32) -> f32 {
        let [b0, b1, a1, a2] = self.c;
        for [x1, x2, y1, y2] in &mut self.s {
            let y = mul_add(b0, x + *x2, b1 * *x1) - mul_add(a1, *y1, a2 * *y2);
            (*x2, *x1, *y2, *y1) = (*x1, x, *y1, y);
            x = y;
        }
        x
    }

    pub fn reset(&mut self) {
        self.s = [[0.0; 4]; 2];
    }
}
