//! The part of a prepared string that is heard as metal. A bolt lies loose on it: a strong swing throws it up, it falls
//! back, hits the string somewhere in its next swing and rings, never twice the same; as the string calms down it
//! bounces lower and faster, then lies still. A screw is held tight, but its thread grinds along the string whenever
//! that moves fast: a sizzle that comes and goes.

use std::f32::consts::TAU;

use crate::xorshift;

#[derive(Clone, Copy, Default)]
struct Ring {
    c1: f32,
    c2: f32,
    gain: f32,
    y1: f32,
    y2: f32,
}

#[derive(Clone)]
pub struct LooseObject {
    rings: [Ring; 3],
    bolt: bool,
    started: bool,
    seed: u32,
    step: f32,
    gravity: f32,
    lowest: f32,
    longest: f32,
    height: f32,
    speed: f32,
    last: f32,
    grip: f32,
    grip_target: f32,
    grip_k: f32,
    air: f32,
    air_k: f32,
    grip_time: i32,
    counter: i32,
    flight: i32,
}

impl Default for LooseObject {
    fn default() -> Self {
        Self {
            rings: Default::default(),
            bolt: true,
            started: false,
            seed: 0x51ed_270b,
            step: 0.03,
            gravity: 0.0,
            lowest: 0.01,
            longest: 0.0,
            height: 0.0,
            speed: 0.0,
            last: 0.0,
            grip: 0.0,
            grip_target: 0.0,
            grip_k: 0.01,
            air: 0.0,
            air_k: 0.3,
            grip_time: 500,
            counter: 0,
            flight: 0,
        }
    }
}

impl LooseObject {
    pub fn reset(&mut self) {
        self.rings = Default::default();
        (self.height, self.speed, self.last) = (0.0, 0.0, 0.0);
        (self.grip, self.grip_target, self.air) = (0.0, 0.0, 0.0);
        self.started = false;
        (self.counter, self.flight) = (0, 0);
    }

    pub fn prepare(&mut self, fs: f32, fundamental: f32, bolt: bool, size: f32, seed: u32) {
        self.bolt = bolt;
        self.seed = if seed != 0 { seed } else { 0x51ed_270b };
        let size = size.clamp(0.0, 1.0);
        self.step = TAU * fundamental.clamp(20.0, 4000.0) / fs;
        // Below this swing gravity keeps the bolt on the string. A heavy one is harder to throw.
        let rest = 0.006 + 0.010 * size;
        self.gravity = rest * self.step * self.step;
        self.lowest = rest;
        self.longest = 0.5 * self.gravity * 0.050 * fs;
        self.air_k = 1.0 - (-TAU * 3500.0 / fs).exp();
        self.grip_k = 1.0 - (-1.0 / (0.004 * fs)).exp();
        self.grip_time = ((0.011 * fs) as i32).max(1);
        // The metal's own tones: lower for a big one, a little different for every note.
        let (tones, times) = if bolt {
            ([2350.0, 4120.0, 6680.0], [0.020, 0.013, 0.008])
        } else {
            ([5200.0, 7450.0, 9900.0], [0.0035, 0.0028, 0.0022])
        };
        for (i, ring) in self.rings.iter_mut().enumerate() {
            let tone: f32 = tones[i];
            let time: f32 = times[i];
            let hz = (tone * (1.35 - 0.6 * size) * (0.88 + 0.24 * xorshift(&mut self.seed)))
                .min(0.44 * fs);
            let r = (-1.0 / (time * fs)).exp();
            ring.c1 = 2.0 * r * (TAU * hz / fs).cos();
            ring.c2 = -r * r;
            ring.gain = (TAU * hz / fs).sin() * if i == 0 { 1.0 } else { 0.7 };
        }
    }

    /// What the object adds to the sound at the string's `position`, and what it does to the string.
    pub fn process(&mut self, position: f32, size: f32) -> (f32, f32) {
        if !self.started {
            self.started = true;
            (self.height, self.last) = (position, position);
        }
        let moved = position - self.last;
        self.last = position;
        let (hit, push) = if self.bolt {
            self.bounce(position, moved, size)
        } else {
            (self.grind(moved, size), 0.0)
        };
        let mut out = 0.0;
        for r in &mut self.rings {
            let y = r.gain * hit + r.c1 * r.y1 + r.c2 * r.y2;
            r.y2 = r.y1;
            r.y1 = if y.abs() < 1.0e-9 { 0.0 } else { y };
            out += r.y1;
        }
        (out, push)
    }

    fn bounce(&mut self, position: f32, moved: f32, size: f32) -> (f32, f32) {
        self.speed -= self.gravity;
        self.height += self.speed;
        self.flight = self.flight.saturating_add(1);
        if self.height > position {
            return (0.0, 0.0);
        }
        // Else the string is only carrying it up.
        let landed = self.flight > 6;
        self.flight = 0;
        self.height = position;
        let impact = moved - self.speed;
        if impact <= 0.0 {
            return (0.0, 0.0);
        }
        // It lands on its edge, its head or its thread, and is never in the air for long.
        let longest = self.longest * (0.4 + 0.6 * xorshift(&mut self.seed));
        let thrown = moved + impact * (0.25 + 0.5 * xorshift(&mut self.seed));
        self.speed = thrown.min(longest);
        // In units of the string's swing, whatever its pitch.
        let strength = (impact / self.step).min(1.5);
        if !landed || strength < self.lowest * 0.25 {
            return (0.0, 0.0);
        }
        let loud = 0.6 + 0.8 * xorshift(&mut self.seed);
        let sign = if xorshift(&mut self.seed) < 0.5 {
            -1.0
        } else {
            1.0
        };
        let hit = strength.sqrt() * (0.075 + 0.10 * size) * loud * sign;
        (hit, -0.12 * size * strength)
    }

    fn grind(&mut self, moved: f32, size: f32) -> f32 {
        // How well the thread bites changes about ninety times a second.
        self.counter -= 1;
        if self.counter <= 0 {
            let time = xorshift(&mut self.seed) * self.grip_time as f32;
            self.counter = self.grip_time / 2 + time as i32;
            let r = xorshift(&mut self.seed);
            self.grip_target = r * r * 1.9;
        }
        self.grip += self.grip_k * (self.grip_target - self.grip);
        let slide = (moved.abs() / self.step - self.lowest * 0.4).max(0.0);
        let noise = 2.0 * xorshift(&mut self.seed) - 1.0;
        // Single crackles between the hiss.
        let crackle = if xorshift(&mut self.seed) < 0.012 {
            5.0 * noise
        } else {
            0.0
        };
        let raw = (noise + crackle) * self.grip * slide.sqrt() * slide / (slide + 0.01)
            * (0.006 + 0.013 * size);
        self.air = crate::flush(self.air + self.air_k * (raw - self.air));
        raw - 0.7 * self.air
    }
}
