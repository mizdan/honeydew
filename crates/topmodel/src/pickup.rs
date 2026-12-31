//! The pickup: a DC blocker, the transducer's curve and its filter.

use std::f32::consts::PI;

use crate::{Pickup, flush};

/// A second-order filter, transposed direct form II.
#[derive(Clone, Copy, Default)]
pub struct Biquad {
    pub b: [f32; 3],
    pub a: [f32; 2],
    s: [f32; 2],
}

impl Biquad {
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    pub fn reset(&mut self) {
        self.s = [0.0; 2];
    }

    pub fn flush(&mut self) {
        self.s = self.s.map(flush);
    }

    /// Sets the coefficients from b and a over a0.
    pub fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        let scale = 1.0 / a[0];
        self.b = b.map(|b| b * scale);
        self.a = [a[1] * scale, a[2] * scale];
    }
}

/// cos w0 and α of a filter at `hz` with quality `q`.
fn angle(hz: f32, q: f32, fs: f32) -> (f32, f32) {
    let w = 2.0 * PI * hz / fs;
    (w.cos(), w.sin() / (2.0 * q))
}

#[derive(Clone)]
pub struct PickupModel {
    fs: f32,
    kind: Pickup,
    drive: f32,
    filter: Biquad,
    /// The dual coil's low cut.
    second: Option<Biquad>,
    dc_x: f32,
    dc_y: f32,
}

impl PickupModel {
    pub fn new(fs: f32) -> Self {
        Self {
            fs,
            kind: Pickup::Magnetic,
            drive: 0.3,
            filter: Biquad::default(),
            second: None,
            dc_x: 0.0,
            dc_y: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.filter.reset();
        if let Some(second) = &mut self.second {
            second.reset();
        }
        (self.dc_x, self.dc_y) = (0.0, 0.0);
    }

    pub fn flush(&mut self) {
        self.filter.flush();
        if let Some(second) = &mut self.second {
            second.flush();
        }
        self.dc_y = flush(self.dc_y);
    }

    pub fn configure(&mut self, kind: Pickup, drive: f32, tone: f32) {
        self.kind = kind;
        self.drive = drive.clamp(0.0, 1.0);
        let tone = tone.clamp(0.0, 1.0);
        let nyquist = (f64::from(self.fs) * 0.49) as f32;
        match kind {
            Pickup::Magnetic => {
                self.low_pass(
                    (1600.0 + 4200.0 * (tone * tone)).clamp(200.0, nyquist),
                    0.85,
                );
            }
            Pickup::Electrostatic => {
                self.low_pass((6500.0 + 5500.0 * tone).clamp(1000.0, nyquist), 1.15);
            }
            Pickup::DualCoil => {
                // Two coils out of phase: a notch, and hardly any low bass.
                let (cos, alpha) =
                    angle((1100.0 + 700.0 * tone).clamp(400.0, nyquist), 1.6, self.fs);
                let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
                self.filter.set([1.0, -2.0 * cos, 1.0], a);
                let (cos, alpha) = angle(115.0, 0.707, self.fs);
                let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
                let edge = (1.0 + cos) * 0.5;
                self.second
                    .get_or_insert_default()
                    .set([edge, -(1.0 + cos), edge], a);
                return;
            }
            Pickup::Microphone => {
                let hz = (5500.0 + 8500.0 * (tone * tone)).clamp(1500.0, nyquist);
                self.low_pass(hz, 0.707);
            }
            Pickup::Piezo => self.low_pass(nyquist.min(18_000.0), 0.707),
        }
        self.second = None;
    }

    fn low_pass(&mut self, hz: f32, q: f32) {
        let (cos, alpha) = angle(hz, q, self.fs);
        let edge = (1.0 - cos) * 0.5;
        self.filter.set(
            [edge, 1.0 - cos, edge],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        // About 3.5 Hz, which keeps a piano's lowest string.
        let signal = input - self.dc_x + 0.9995 * self.dc_y;
        (self.dc_x, self.dc_y) = (input, signal);
        let drive = self.drive;
        let shaped = match self.kind {
            Pickup::Magnetic => {
                // The flux grows as the tine nears the magnet: a second harmonic that growls.
                let x = signal * (1.0 + 2.4 * drive);
                let asym = 0.40 * drive;
                (x + asym * x * x.abs()) / (1.0 + asym * x.abs() + 0.65 * x * x)
            }
            Pickup::Electrostatic => {
                let x = signal * (1.0 + 2.2 * drive);
                let gap = (1.0 - 0.42 * drive * x).max(0.18);
                ((x / gap) * 0.85).tanh()
            }
            Pickup::DualCoil => {
                let x = signal * (1.0 + 3.0 * drive);
                (x + 0.25 * drive * x * x.abs()).tanh()
            }
            Pickup::Piezo => (signal * (1.0 + drive * 0.8)).tanh(),
            Pickup::Microphone => (signal * (1.0 + drive * 0.5)).tanh(),
        };
        let filtered = self.filter.process(shaped);
        match &mut self.second {
            Some(second) => second.process(filtered),
            None => filtered,
        }
    }
}
