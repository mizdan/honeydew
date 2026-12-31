//! Oversampling around the distorting stages, so that the harmonics they make past the sample rate's reach don't fold
//! back as false tones. Rustortion resamples in blocks, which delays the sound; the host here doesn't make up for a
//! plugin's delay, so these are half-band filters of all-passes, which take a few samples and no block.

use crate::filters::mul_add;

/// The most a sample is split into.
pub const MOST: usize = 8;

/// Doubles or halves the rate with `2 * N` all-pass sections.
#[derive(Clone, Copy)]
struct Half<const N: usize> {
    c: [[f32; N]; 2],
    /// The last input and output of each section, on the way up and on the way down.
    up: [[[f32; 2]; N]; 2],
    down: [[[f32; 2]; N]; 2],
}

#[inline(always)]
fn chain<const N: usize>(c: &[f32; N], s: &mut [[f32; 2]; N], mut x: f32) -> f32 {
    for (c, [x1, y1]) in c.iter().zip(s) {
        let y = mul_add(*c, x - *y1, *x1);
        (*x1, *y1) = (x, y);
        x = y;
    }
    x
}

impl<const N: usize> Half<N> {
    /// An elliptic half-band whose transition is `band` of the higher rate to either side of its quarter.
    fn new(band: f64) -> Self {
        use std::f64::consts::PI;
        let k = ((1.0 - band * 2.0) * PI / 4.0).tan().powi(2);
        let root = (1.0 - k * k).powf(0.25);
        let e = 0.5 * (1.0 - root) / (1.0 + root);
        let e4 = e.powi(4);
        let q = e * (1.0 + e4 * (2.0 + e4 * (15.0 + 150.0 * e4)));
        let order = (4 * N + 1) as f64;
        let coefficient = |i: usize| {
            let turn = (i + 1) as f64 * PI / order;
            let sign = |i: i32| if i % 2 == 0 { 1.0 } else { -1.0 };
            let top: f64 = (0..8)
                .map(|i| sign(i) * q.powi(i * (i + 1)) * (f64::from(2 * i + 1) * turn).sin())
                .sum();
            let bottom: f64 = (1..8)
                .map(|i| sign(i) * q.powi(i * i) * (f64::from(2 * i) * turn).cos())
                .sum();
            let w = (top * q.powf(0.25) / (bottom + 0.5)).powi(2);
            let x = ((1.0 - w * k) * (1.0 - w / k)).sqrt() / (1.0 + w);
            ((1.0 - x) / (1.0 + x)) as f32
        };
        Self {
            c: std::array::from_fn(|path| std::array::from_fn(|i| coefficient(2 * i + path))),
            up: [[[0.0; 2]; N]; 2],
            down: [[[0.0; 2]; N]; 2],
        }
    }

    /// The first half of `x` becomes all of it, at twice the rate.
    fn double(&mut self, x: &mut [f32]) {
        for i in (0..x.len() / 2).rev() {
            x[2 * i] = x[i];
        }
        for pair in x.as_chunks_mut::<2>().0 {
            let [a, b] = &mut self.up;
            pair[1] = chain(&self.c[1], b, pair[0]);
            pair[0] = chain(&self.c[0], a, pair[0]);
        }
    }

    /// `x` becomes the first half of it, at half the rate.
    fn halve(&mut self, x: &mut [f32]) {
        for i in 0..x.len() / 2 {
            let [a, b] = &mut self.down;
            let late = chain(&self.c[0], a, x[2 * i + 1]);
            let early = chain(&self.c[1], b, x[2 * i]);
            x[i] = 0.5 * (late + early);
        }
    }

    fn reset(&mut self) {
        self.up = [[[0.0; 2]; N]; 2];
        self.down = [[[0.0; 2]; N]; 2];
    }
}

/// Each doubling needs less than the one before: the sound takes a smaller share of its band.
pub struct Oversampler {
    first: Half<5>,
    second: Half<2>,
    third: Half<2>,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self {
            first: Half::new(0.02),
            second: Half::new(0.13),
            third: Half::new(0.19),
        }
    }
}

impl Oversampler {
    /// Brings the first `x.len() / times` samples of `x` to `times` the rate.
    pub fn up(&mut self, x: &mut [f32], times: usize) {
        let n = x.len() / times;
        if times >= 2 {
            self.first.double(&mut x[..2 * n]);
        }
        if times >= 4 {
            self.second.double(&mut x[..4 * n]);
        }
        if times >= 8 {
            self.third.double(&mut x[..8 * n]);
        }
    }

    /// The way back, to the first `x.len() / times` samples.
    pub fn down(&mut self, x: &mut [f32], times: usize) {
        let n = x.len() / times;
        if times >= 8 {
            self.third.halve(&mut x[..8 * n]);
        }
        if times >= 4 {
            self.second.halve(&mut x[..4 * n]);
        }
        if times >= 2 {
            self.first.halve(&mut x[..2 * n]);
        }
    }

    pub fn reset(&mut self) {
        self.first.reset();
        self.second.reset();
        self.third.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(hz: f32, rate: f32, len: usize) -> Vec<f32> {
        let turns = |i: usize| f64::from(hz) * i as f64 / f64::from(rate);
        (0..len)
            .map(|i| (TAU * turns(i).fract() as f32).sin())
            .collect()
    }

    /// How strong `hz` is in `x`, dB, by its second half.
    fn db(x: &[f32], hz: f32, rate: f32) -> f32 {
        let x = &x[x.len() / 2..];
        let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let window = 0.5 - 0.5 * (TAU * i as f32 / x.len() as f32).cos();
            let (sin, cos) =
                (TAU * (f64::from(hz) * i as f64 / f64::from(rate)).fract() as f32).sin_cos();
            re += v * cos * window;
            im += v * sin * window;
            all += window;
        }
        20.0 * (2.0 * re.hypot(im) / all + 1e-9).log10()
    }

    #[test]
    fn what_is_heard_passes_and_its_images_do_not() {
        for times in [2, 4, 8] {
            for hz in [100.0, 5_000.0, 15_000.0, 20_000.0] {
                let mut over = Oversampler::default();
                let mut x = sine(hz, 48_000.0, 9_600);
                x.resize(9_600 * times, 0.0);
                over.up(&mut x, times);
                let rate = 48_000.0 * times as f32;
                assert!(db(&x, hz, rate).abs() < 0.05, "{times}x {hz}");
                for m in 1..times {
                    // The images mirror about each multiple of the old rate.
                    let near = 48_000.0 * m.div_ceil(2) as f32;
                    let image = if m % 2 == 1 { near - hz } else { near + hz };
                    let left = db(&x, image, rate);
                    assert!(left < -70.0, "{times}x {hz}: {image} at {left} dB");
                }
                over.down(&mut x, times);
                assert!(db(&x[..9_600], hz, 48_000.0).abs() < 0.1, "{times}x {hz}");
            }
        }
    }

    #[test]
    fn what_would_fold_back_is_gone() {
        for (times, hz) in [(2, 30_000.0), (4, 30_000.0), (4, 70_000.0), (8, 170_000.0)] {
            let rate = 48_000.0 * times as f32;
            let mut x = sine(hz, rate, 9_600 * times);
            Oversampler::default().down(&mut x, times);
            let peak = x[4_800..9_600].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak < 0.0002, "{times}x {hz}: {peak}");
        }
    }

    /// A few samples late, not a block.
    #[test]
    fn it_hardly_delays() {
        let mut x = vec![0.0; 256 * 4];
        x[0] = 1.0;
        let mut over = Oversampler::default();
        over.up(&mut x, 4);
        over.down(&mut x, 4);
        let peak = (0..256).max_by(|&a, &b| x[a].abs().total_cmp(&x[b].abs()));
        assert!(peak.unwrap() <= 6, "{peak:?}");
    }
}
