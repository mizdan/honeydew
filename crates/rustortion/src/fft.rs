//! The Fourier transform the cabinets are convolved with: one size, real and imaginary parts apart, for SIMD lanes.

/// The transform's length.
pub const SIZE: usize = 256;
/// The parts of a real signal's transform that say everything: up to half the rate.
pub const BINS: usize = SIZE / 2 + 1;

pub struct Fft {
    /// Each pass's turns, one pass after another: 1, 2, 4… of them.
    cos: [f32; SIZE],
    sin: [f32; SIZE],
    order: [u8; SIZE],
}

/// A real signal's transform.
#[derive(Clone, Copy)]
pub struct Spectrum {
    pub re: [f32; BINS],
    pub im: [f32; BINS],
}

impl Spectrum {
    pub const ZERO: Self = Self {
        re: [0.0; BINS],
        im: [0.0; BINS],
    };

    /// Adds `a * b`.
    pub fn add_product(&mut self, a: &Self, b: &Self) {
        for k in 0..BINS {
            self.re[k] += a.re[k] * b.re[k] - a.im[k] * b.im[k];
            self.im[k] += a.re[k] * b.im[k] + a.im[k] * b.re[k];
        }
    }
}

impl Default for Fft {
    fn default() -> Self {
        let (mut cos, mut sin) = ([0.0; SIZE], [0.0; SIZE]);
        let mut half = 1;
        while half < SIZE {
            for k in 0..half {
                let turn = -std::f64::consts::PI * k as f64 / half as f64;
                (cos[half + k], sin[half + k]) = (turn.cos() as f32, turn.sin() as f32);
            }
            half *= 2;
        }
        Self {
            cos,
            sin,
            order: std::array::from_fn(|i| (i as u8).reverse_bits()),
        }
    }
}

impl Fft {
    /// In place, on input in bit-reversed order.
    fn run(&self, re: &mut [f32; SIZE], im: &mut [f32; SIZE]) {
        let mut half = 1;
        while half < SIZE {
            let (cos, sin) = (&self.cos[half..2 * half], &self.sin[half..2 * half]);
            let pairs = re.chunks_exact_mut(2 * half);
            for (re, im) in pairs.zip(im.chunks_exact_mut(2 * half)) {
                let ((re0, re1), (im0, im1)) = (re.split_at_mut(half), im.split_at_mut(half));
                let (im0, im1) = (&mut im0[..half], &mut im1[..half]);
                let (re0, re1) = (&mut re0[..half], &mut re1[..half]);
                for k in 0..half {
                    let (c, s) = (cos[k], sin[k]);
                    let (r, i) = (re1[k] * c - im1[k] * s, re1[k] * s + im1[k] * c);
                    (re1[k], im1[k]) = (re0[k] - r, im0[k] - i);
                    (re0[k], im0[k]) = (re0[k] + r, im0[k] + i);
                }
            }
            half *= 2;
        }
    }

    pub fn forward(&self, x: &[f32; SIZE]) -> Spectrum {
        let mut re = self.order.map(|i| x[usize::from(i)]);
        let mut im = [0.0; SIZE];
        self.run(&mut re, &mut im);
        Spectrum {
            re: std::array::from_fn(|k| re[k]),
            im: std::array::from_fn(|k| im[k]),
        }
    }

    pub fn inverse(&self, x: &Spectrum) -> [f32; SIZE] {
        // A forward one of the conjugate; the upper half mirrors the lower.
        let bin = |k: usize| if k < BINS { (k, -1.0) } else { (SIZE - k, 1.0) };
        let mut re = self.order.map(|i| x.re[bin(usize::from(i)).0]);
        let mut im = self.order.map(|i| {
            let (k, sign) = bin(usize::from(i));
            sign * x.im[k]
        });
        self.run(&mut re, &mut im);
        re.map(|x| x / SIZE as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_transform_and_back() {
        let x: [f32; SIZE] =
            std::array::from_fn(|i| ((i * i * 7 + i * 3) % 101) as f32 / 50.0 - 1.0);
        let fft = Fft::default();
        let y = fft.forward(&x);
        for k in [0, 1, 17, 64, 127, 128] {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &x) in x.iter().enumerate() {
                let turn = -std::f64::consts::TAU * (i * k % SIZE) as f64 / SIZE as f64;
                re += f64::from(x) * turn.cos();
                im += f64::from(x) * turn.sin();
            }
            let off = (f64::from(y.re[k]) - re).hypot(f64::from(y.im[k]) - im);
            assert!(off < 1e-4, "{k}: {off}");
        }
        let back = fft.inverse(&y);
        assert!(x.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-6));
    }
}
