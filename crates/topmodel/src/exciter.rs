//! What sets the resonator moving: the force of a hammer, a pick, a bow or a scatter of grains, sample by sample.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::f64;

use crate::{Exciter, NoteSettings, sin};

#[derive(Clone, Copy, PartialEq)]
enum BowStage {
    Idle,
    Attack,
    Sustain,
    Release,
}

#[derive(Clone)]
pub struct ExciterModel {
    fs: f64,
    kind: Exciter,
    active: bool,
    rng: u32,
    velocity: f32,
    stiffness: f32,
    click: f32,
    grit: f32,
    density: f32,
    /// The hardness as this velocity feels it.
    hardness: f32,
    /// Samples since the strike.
    phase: f32,
    // Hammer.
    contact_samples: f32,
    felt_power: f32,
    peak_force: f32,
    click_samples: f32,
    click_hz: f32,
    // Pick.
    pluck: f32,
    pluck_samples: f32,
    // Bow.
    bow_speed: f32,
    bow_force: f32,
    pressure: f32,
    stage: BowStage,
    bow_env: f32,
    bow_attack: f32,
    bow_release: f32,
    bow_period: f32,
    bow_phase: f32,
    bow_beta: f32,
    vibrato_phase: f32,
    bow_age: u64,
    bite_samples: f32,
    thermal_phase: f32,
    bend: f32,
    bow_low: f32,
    bow_low_k: f32,
    // Grains.
    scatter_samples: f32,
    grain_r: f32,
    grain_cos: f32,
    grain_y: [f32; 2],
    // The tool's own knock.
    knock: f32,
    knock_env: f32,
    knock_decay: f32,
    knock_phase: f32,
    knock_step: f32,
    knock_low: f32,
    knock_low_k: f32,
}

impl ExciterModel {
    pub fn new(fs: f32) -> Self {
        Self {
            fs: f64::from(fs),
            kind: Exciter::Strike,
            active: false,
            rng: 123_456_789,
            velocity: 0.8,
            stiffness: 0.5,
            click: 0.35,
            grit: 0.35,
            density: 0.6,
            hardness: 0.5,
            phase: 0.0,
            contact_samples: 100.0,
            felt_power: 2.0,
            peak_force: 1.0,
            click_samples: 50.0,
            click_hz: 3500.0,
            pluck: 0.0,
            pluck_samples: 50.0,
            bow_speed: 0.5,
            bow_force: 0.5,
            pressure: 1.0,
            stage: BowStage::Idle,
            bow_env: 0.0,
            bow_attack: 2400.0,
            bow_release: 2000.0,
            bow_period: 100.0,
            bow_phase: 0.0,
            bow_beta: 0.12,
            vibrato_phase: 0.0,
            bow_age: 0,
            bite_samples: 220.0,
            thermal_phase: 0.0,
            bend: 1.0,
            bow_low: 0.0,
            bow_low_k: 0.35,
            scatter_samples: 500.0,
            grain_r: 0.85,
            grain_cos: 1.0,
            grain_y: [0.0; 2],
            knock: 0.0,
            knock_env: 0.0,
            knock_decay: 0.99,
            knock_phase: 0.0,
            knock_step: 0.3,
            knock_low: 0.0,
            knock_low_k: 0.1,
        }
    }

    pub fn reset(&mut self) {
        let pressure = self.pressure;
        *self = Self::new(self.fs as f32);
        self.pressure = pressure;
    }

    pub fn kind(&self) -> Exciter {
        self.kind
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_bend(&mut self, factor: f32) {
        self.bend = factor.clamp(0.25, 4.0);
    }

    /// Leaning into the key presses the bow harder; 1 is the force the knob sets.
    pub fn set_pressure(&mut self, scale: f32) {
        self.pressure = scale;
    }

    /// Starts `note` at `hz`. Its hardness, contact point and click are the voice's: a little different every time.
    pub fn trigger(&mut self, hz: f32, velocity: f32, note: &NoteSettings) {
        let fs = self.fs;
        let samples = |seconds: f32, least: f32| ((f64::from(seconds) * fs) as f32).max(least);
        self.kind = note.exciter;
        let hz = hz.clamp(20.0, 16_000.0);
        let velocity = velocity.clamp(0.02, 1.0);
        self.velocity = velocity;
        self.active = true;
        self.phase = 0.0;

        let hardness =
            (note.hardness * velocity.powf(0.46) + 0.32 * (velocity - 0.5)).clamp(0.04, 0.98);
        self.hardness = hardness;
        self.stiffness = note.stiffness.clamp(0.05, 0.95);
        self.click = note.click.clamp(0.0, 1.0);
        self.grit = note.grit.clamp(0.0, 1.0);
        self.density = note.density.clamp(0.02, 1.0);

        // Contact: about 1.2 ms in the bass down to 0.18 ms in the treble, shorter for a hard strike.
        let pitch = (hz.max(27.5) / 261.63).powf(-0.35);
        let touch = velocity.clamp(0.05, 1.0).powf(-0.22);
        let contact = 0.00060 * pitch * touch * (1.15 - 0.70 * hardness);
        self.contact_samples = samples(contact.clamp(0.00015, 0.0022), 2.0);
        self.felt_power = 1.8 + 1.2 * hardness;
        self.peak_force = velocity * (0.75 + 0.45 * hardness);

        // From 70 % hardness on the tool is heard hitting the string.
        let hard = ((hardness - 0.70) / 0.28).clamp(0.0, 1.0);
        let attack = hard * hard * (3.0 - 2.0 * hard);
        self.peak_force *= 1.0 + 0.45 * attack;
        let (share, seconds, tone) = match self.kind {
            Exciter::Strike => (1.0, 0.0022, 2600.0),
            Exciter::Pluck => (0.8, 0.0011, 4300.0),
            _ => (0.0, 0.0011, 4300.0),
        };
        self.knock = velocity * attack * (0.45 + 0.55 * self.click) * share;
        self.knock_env = 1.0;
        self.knock_decay = (-1.0 / (seconds * fs)).exp() as f32;
        self.knock_step = (f64::consts::TAU * (tone / fs).min(0.2)) as f32;
        self.knock_phase = 0.0;
        self.knock_low = 0.0;
        self.knock_low_k = (1.0 - (-f64::consts::TAU * 900.0 / fs).exp()) as f32;

        let click: f32 = 0.0012 * (1.2 - 0.6 * hardness);
        self.click_samples = samples(click.clamp(0.0002, 0.0025), 2.0);
        self.click_hz = 1800.0 + 1200.0 * hardness;

        self.pluck = velocity * (1.55 + 0.85 * hardness) * (1.0 + 0.35 * attack);
        let pluck = (0.28 / hz) * (0.85 - 0.35 * hardness);
        self.pluck_samples = samples(pluck.clamp(0.00035, 0.0035), 4.0);

        self.bow_speed = (note.bow_speed * (0.4 + 0.6 * velocity)).clamp(0.05, 1.5);
        self.bow_force = (note.bow_force * (0.3 + 0.7 * velocity)).clamp(0.05, 1.5);
        self.bow_attack = samples(
            (0.003 + 0.015 * (1.0 - velocity)) * (1.15 - 0.50 * hardness),
            10.0,
        );
        self.bow_release = samples(0.035, 16.0);
        self.bow_env = 0.0;
        self.stage = BowStage::Attack;
        self.bow_period = (fs / f64::from(hz)) as f32;
        self.bow_phase = 0.0;
        self.bow_beta = note.contact.clamp(0.08, 0.22);
        self.vibrato_phase = 0.0;
        self.bow_age = 0;
        self.bite_samples = (0.005 * fs as f32).max(8.0);
        let bridge = (8500.0 + 6500.0 * hardness).clamp(4000.0, (fs * 0.46) as f32);
        self.bow_low_k = ((f64::consts::TAU * f64::from(bridge) / fs) as f32).clamp(0.05, 0.95);
        self.bow_low = 0.0;

        self.scatter_samples = samples((note.scatter_ms * 0.001).clamp(0.001, 0.15), 8.0);
        let grain = (300.0 + 7000.0 * hardness).clamp(150.0, (fs * 0.45) as f32);
        self.grain_r = 0.82 + 0.12 * hardness;
        self.grain_cos = ((f64::consts::TAU * f64::from(grain) / fs) as f32).cos();
        self.grain_y = [0.0; 2];
    }

    pub fn release(&mut self) {
        if self.kind == Exciter::Bow {
            self.stage = BowStage::Release;
        }
    }

    /// The next sample of force, given the resonator's `velocity` at the contact point.
    pub fn process(&mut self, velocity: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        match self.kind {
            Exciter::Strike => self.strike(velocity),
            Exciter::Pluck => self.pluck(),
            Exciter::Bow => self.bow(velocity),
            Exciter::Noise => self.scatter(),
        }
    }

    /// A felt hammer's contact, sin^p, which the string's own movement stiffens or cushions; and its click.
    fn strike(&mut self, feedback: f32) -> f32 {
        if self.phase >= self.contact_samples {
            self.active = false;
            return 0.0;
        }
        let compression = (PI * (self.phase / self.contact_samples)).sin();
        let relative = 1.0 - (feedback * 0.16).clamp(-0.45, 0.45);
        let mut force = self.peak_force * relative * compression.max(0.0).powf(self.felt_power);
        if self.phase < self.click_samples && self.click > 0.01 {
            let at = self.phase / self.click_samples;
            let env = (PI * at).sin() * (1.0 - at);
            let turn = f64::from(self.click_hz) * (f64::from(self.phase) / self.fs);
            let wave = ((f64::consts::TAU * turn) as f32).sin();
            force += self.click * self.velocity * 0.55 * env * wave * relative;
        }
        self.phase += 1.0;
        force
    }

    /// A pick's two-sample rise, its snap back and its scrape.
    fn pluck(&mut self) -> f32 {
        const RISE: f32 = 2.0;
        if self.phase >= self.pluck_samples.min(80.0) {
            self.active = false;
            return 0.0;
        }
        let snap = 1.0 / (14.0 * (1.15 - 0.75 * self.stiffness)).max(3.0);
        let push = if self.phase <= RISE {
            self.pluck * (FRAC_PI_2 * (self.phase / RISE)).sin()
        } else {
            self.pluck * (-(self.phase - RISE) * snap).exp()
        };
        let mut scrape = 0.0;
        if self.hardness > 0.35 || self.click > 0.10 {
            let env = (-self.phase * 0.25).exp();
            let noise = self.random() * 2.0 - 1.0;
            scrape = (0.08 + 0.25 * self.click) * noise * self.pluck * env;
        }
        self.phase += 1.0;
        push + scrape
    }

    /// A bow's stick and slip: the string goes along with the hair, then snaps back.
    fn bow(&mut self, feedback: f32) -> f32 {
        match self.stage {
            BowStage::Attack => {
                self.bow_env += 1.0 / self.bow_attack;
                if self.bow_env >= 1.0 {
                    self.bow_env = 1.0;
                    self.stage = BowStage::Sustain;
                }
            }
            BowStage::Sustain => {}
            BowStage::Release => {
                self.bow_env -= 1.0 / self.bow_release;
                if self.bow_env <= 0.0 {
                    self.bow_env = 0.0;
                    self.stage = BowStage::Idle;
                    self.active = false;
                    return 0.0;
                }
            }
            BowStage::Idle => {
                self.active = false;
                return 0.0;
            }
        }
        let env = 0.35 + 0.65 * sin(FRAC_PI_2 * self.bow_env);

        // The player's vibrato, 5.2 Hz, sets in after 150 ms.
        self.bow_age += 1;
        let fs = self.fs as f32;
        let onset = ((self.bow_age as f32 - 0.15 * fs) / (0.30 * fs)).clamp(0.0, 1.0);
        self.vibrato_phase += (f64::consts::TAU * 5.2 / self.fs) as f32;
        if self.vibrato_phase >= TAU {
            self.vibrato_phase -= TAU;
        }
        let vibrato = 1.0 + 0.08 * sin(self.vibrato_phase) * onset;

        let period = (self.bow_period / self.bend).max(2.0);
        self.bow_phase += 1.0;
        if self.bow_phase >= period {
            self.bow_phase -= period;
        }
        let at = (self.bow_phase / period).clamp(0.0, 1.0);

        let speed = self.bow_speed * env;
        let normal = self.bow_force * self.pressure * (0.45 + 0.55 * self.velocity) * env * vibrato;
        let relative = speed - (feedback * 0.12).clamp(-1.5, 1.5);
        let corner = if at < self.bow_beta {
            1.0 - 2.0 * (at / self.bow_beta)
        } else {
            (at - self.bow_beta) / (1.0 - self.bow_beta) * 2.0 - 1.0
        };

        // Friction falls with the speed between hair and string, and drifts as the rosin warms.
        const V0: f32 = 0.20;
        let (sticking, sliding) = (0.85 + 0.35 * self.grit, 0.25 + 0.10 * self.grit);
        let friction =
            sliding + (sticking - sliding) * (1.0 / (1.0 + (relative * relative) / (V0 * V0)));
        self.thermal_phase += (87.0 / self.fs) as f32;
        if self.thermal_phase > TAU {
            self.thermal_phase -= TAU;
        }
        let warmth = 1.0 + 0.035 * self.grit * sin(self.thermal_phase);
        let noise = self.random() * 2.0 - 1.0;
        let raw = normal * friction * corner * warmth + self.grit * 0.12 * normal * noise * env;

        self.bow_low += self.bow_low_k * (raw - self.bow_low);
        let mut force = (0.55 * self.bow_low + 0.45 * raw) * 0.038;
        if self.bow_age < self.bite_samples as u64 {
            // The hair's first bite.
            let at_bite = self.bow_age as f32 / self.bite_samples;
            let bite = (1.0 - at_bite) * (-2.5 * at_bite).exp();
            let sign = if at < self.bow_beta { -1.0 } else { 1.0 };
            force += self.velocity * (0.05 + 0.09 * self.hardness) * bite * sign;
        }
        force.clamp(-0.40, 0.40)
    }

    /// Grains at random moments, through a resonant filter that gives them their material.
    fn scatter(&mut self) -> f32 {
        if self.phase >= self.scatter_samples {
            self.active = false;
            return 0.0;
        }
        let at = self.phase / self.scatter_samples;
        let env = (1.0 - at) * (-2.8 * at).exp();
        let mut grain = 0.0;
        if self.random() < (self.density * 0.35).clamp(0.02, 0.70) {
            grain = (self.random() * 2.0 - 1.0) * env * self.velocity * 3.5;
        }
        let (r, [y1, y2]) = (self.grain_r, self.grain_y);
        let y = (1.0 - r) * grain + 2.0 * r * self.grain_cos * y1 - (r * r) * y2;
        self.grain_y = [y, y1];
        self.phase += 1.0;
        (y * 1.4).clamp(-0.9, 0.9)
    }

    /// The sound of the tool itself, which reaches the ear without going through the string.
    pub fn knock(&mut self) -> f32 {
        if self.knock <= 0.0 {
            return 0.0;
        }
        let noise = self.random() * 2.0 - 1.0;
        let raw = self.knock_env * (0.55 * noise + 0.75 * self.knock_phase.sin());
        self.knock_phase += self.knock_step;
        if self.knock_phase >= TAU {
            self.knock_phase -= TAU;
        }
        self.knock_env *= self.knock_decay;
        let level = self.knock;
        if self.knock_env < 1.0e-4 {
            self.knock = 0.0;
        }
        // No thud: that is the string's part.
        self.knock_low += self.knock_low_k * (raw - self.knock_low);
        if self.knock <= 0.0 {
            return 0.0;
        }
        level * (raw - self.knock_low)
    }

    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng & 0x00ff_ffff) as f32 / 16_777_216.0
    }
}
