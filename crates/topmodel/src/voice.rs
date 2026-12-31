//! One note: exciter, resonator and pickup.

use std::f32::consts::{PI, TAU};
use std::f64;

use crate::exciter::ExciterModel;
use crate::pickup::PickupModel;
use crate::resonator::ResonatorModel;
use crate::{Exciter, NoteSettings, flush, xorshift};

/// The tool's own sound in the pickup.
const KNOCK: f32 = 0.30;
/// The fade that ends a voice, frames.
const FADE: i32 = 64;

/// How a note is played, beyond its key and velocity.
#[derive(Clone, Copy)]
pub struct Play {
    /// The pitch wheel's factor.
    pub bend: f32,
    pub mod_wheel: f32,
    pub pressure: f32,
}

#[derive(Clone)]
pub struct Voice {
    fs: f64,
    active: bool,
    releasing: bool,
    /// Its key is up, but the sustain pedal holds it.
    pub pedalled: bool,
    pub sostenuto: bool,
    /// Frames left of the closing fade.
    fade: Option<i32>,
    key: Option<u8>,
    velocity: f32,
    /// The key's velocity; a roll's strokes vary round it.
    played_velocity: f32,
    settings: NoteSettings,
    /// Frames since the last stroke, and since the key went down.
    age: u64,
    note_age: u64,
    released: u32,
    seed: u32,
    contact: f32,
    /// The pitch wheel's and a slide's factors, and both.
    wheel: f32,
    tuning: f32,
    bend: f32,
    detune: f32,
    mod_wheel: f32,
    pressure: f32,
    vibrato_phase: f32,
    drift_phase: f32,
    release_damper: f32,
    /// A stolen or struck again voice starts where it was: the step, fading.
    join: bool,
    join_offset: f32,
    join_decay: f32,
    last: f32,
    exciter: ExciterModel,
    resonator: ResonatorModel,
    pickup: PickupModel,
}

impl Voice {
    pub fn new(fs: f32, seed: u32) -> Self {
        Self {
            fs: f64::from(fs),
            active: false,
            releasing: false,
            pedalled: false,
            sostenuto: false,
            fade: None,
            key: None,
            velocity: 0.0,
            played_velocity: 0.0,
            settings: NoteSettings::default(),
            age: 0,
            note_age: 0,
            released: 0,
            seed,
            contact: 0.0,
            wheel: 1.0,
            tuning: 1.0,
            bend: 1.0,
            detune: 1.0,
            mod_wheel: 0.0,
            pressure: 0.0,
            vibrato_phase: 0.0,
            drift_phase: 0.0,
            release_damper: 0.35,
            join: false,
            join_offset: 0.0,
            join_decay: (-1.0 / (0.0015 * f64::from(fs))).exp() as f32,
            last: 0.0,
            exciter: ExciterModel::new(fs),
            resonator: ResonatorModel::new(fs),
            pickup: PickupModel::new(fs),
        }
    }

    pub fn reset(&mut self) {
        (self.active, self.releasing) = (false, false);
        (self.pedalled, self.sostenuto) = (false, false);
        self.fade = None;
        self.key = None;
        (self.age, self.note_age, self.released) = (0, 0, 0);
        self.contact = 0.0;
        self.join = false;
        (self.join_offset, self.last) = (0.0, 0.0);
        self.exciter.reset();
        self.resonator.reset();
        self.pickup.reset();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_releasing(&self) -> bool {
        self.releasing
    }

    pub fn plays(&self, key: u8) -> bool {
        self.active && self.key == Some(key)
    }

    pub fn key(&self) -> Option<u8> {
        self.key
    }

    /// Frames since its key went down.
    pub fn note_age(&self) -> u64 {
        self.note_age
    }

    pub fn energy(&self) -> f32 {
        self.resonator.energy()
    }

    /// The velocity at the contact point, which reaches the other strings through the bridge.
    pub fn contact(&self) -> f32 {
        if self.active { self.contact } else { 0.0 }
    }

    pub fn played_velocity(&self) -> f32 {
        self.played_velocity
    }

    pub fn exciter(&self) -> Exciter {
        self.settings.exciter
    }

    pub fn note_on(&mut self, key: u8, velocity: f32, settings: &NoteSettings, play: Play) {
        self.settings = *settings;
        self.sostenuto = false;
        self.set_pressure(play.pressure);

        let same = self.key == Some(key);
        if self.active && same && self.resonator.energy() > 0.0005 {
            self.resonator.restrike(0.35);
        } else {
            self.resonator.reset();
            self.pickup.reset();
        }
        self.join = self.active;

        // Struck again within 250 ms the felt is still compacted, and bites.
        let quarter = 0.25 * self.fs;
        let compaction = if same && self.age > 0 && self.age < quarter as u64 {
            (1.0 - self.age as f32 / quarter as f32) * 0.12
        } else {
            0.0
        };

        self.key = Some(key);
        self.velocity = velocity;
        self.played_velocity = velocity;
        self.active = true;
        (self.releasing, self.pedalled, self.fade) = (false, false, None);
        (self.age, self.note_age, self.released) = (0, 0, 0);
        self.contact = 0.0;
        (self.wheel, self.tuning, self.bend) = (play.bend, 1.0, play.bend);
        self.mod_wheel = play.mod_wheel;

        // No two strokes are the same, but a song always plays the same.
        self.seed = self.seed.wrapping_add(0x6d2b_79f5);
        let mut seed = (u32::from(key) * 1973)
            .wrapping_add(((velocity * 1000.0) as u32).wrapping_mul(9277))
            .wrapping_add(self.seed);
        if seed == 0 {
            seed = 0x1a2b_3c4d;
        }
        let mut wobble = || xorshift(&mut seed) * 2.0 - 1.0;
        let contact = settings.contact.clamp(0.02, 0.98);
        let contact = (contact + wobble() * 0.015 * contact).clamp(0.02, 0.98);
        let hardness = settings.hardness;
        let hardness = (hardness + wobble() * 0.020 * hardness + compaction).clamp(0.02, 0.98);
        let click = (settings.click + compaction * 0.40).clamp(0.0, 1.0);
        self.detune = (wobble() * 0.40 / 1200.0).exp2();
        self.vibrato_phase = xorshift(&mut seed) * TAU;
        self.drift_phase = xorshift(&mut seed) * TAU;

        let base = 440.0 * ((f32::from(key) - 69.0) / 12.0).exp2();
        let struck = NoteSettings {
            contact,
            hardness,
            click,
            ..*settings
        };
        (self.exciter).trigger(base * play.bend * self.detune, velocity, &struck);
        self.exciter.set_bend(play.bend);
        self.resonator.set_seed(seed);
        (self.resonator).configure(base, settings, contact, velocity, play.bend * self.detune);
        (self.pickup).configure(settings.pickup, settings.pickup_drive, settings.pickup_tone);
    }

    /// The next stroke of a roll on a key that is still held.
    pub fn strike_again(&mut self, velocity: f32) {
        let Some(key) = self.key else { return };
        let (pedalled, sostenuto) = (self.pedalled, self.sostenuto);
        let (note_age, played) = (self.note_age, self.played_velocity);
        let (wheel, tuning) = (self.wheel, self.tuning);
        let play = Play {
            bend: self.bend,
            mod_wheel: self.mod_wheel,
            pressure: self.pressure,
        };
        let settings = self.settings;
        self.note_on(key, velocity, &settings, play);
        (self.pedalled, self.sostenuto) = (pedalled, sostenuto);
        (self.note_age, self.played_velocity) = (note_age, played);
        (self.wheel, self.tuning) = (wheel, tuning);
    }

    /// 0..=1: bows harder, or adds vibrato to a struck string.
    pub fn set_pressure(&mut self, pressure: f32) {
        self.pressure = pressure.clamp(0.0, 1.0);
        self.exciter.set_pressure(1.0 + 0.9 * self.pressure);
    }

    pub fn set_morph(&mut self, amount: f32) {
        self.settings.extras.morph = amount;
        self.resonator.set_morph(amount);
    }

    pub fn set_bend(&mut self, factor: f32) {
        self.wheel = factor;
        self.bend = (self.wheel * self.tuning).clamp(0.25, 4.0);
        self.exciter.set_bend(self.bend);
    }

    /// This note's own pitch factor, on top of the wheel's.
    pub fn set_tuning(&mut self, factor: f32) {
        self.tuning = factor;
        self.set_bend(self.wheel);
    }

    pub fn set_mod_wheel(&mut self, amount: f32) {
        self.mod_wheel = amount.clamp(0.0, 1.0);
    }

    /// Lets the key go: `damper` is how short the string then rings, `amount` how far the felt comes down.
    pub fn note_off(&mut self, damper: f32, amount: f32) {
        if !self.active {
            return;
        }
        self.releasing = true;
        self.pedalled = false;
        self.exciter.release();
        // Lifting a bow drops no felt.
        self.release_damper = match self.exciter.kind() {
            Exciter::Bow => damper.max(0.85),
            _ => damper,
        };
        self.resonator.set_damper(amount, self.release_damper);
    }

    /// The pedal moved while this released string still rang.
    pub fn set_damper(&mut self, amount: f32) {
        if self.active && self.releasing && (self.resonator.damper() - amount).abs() > 0.004 {
            self.resonator.set_damper(amount, self.release_damper);
        }
    }

    #[inline]
    pub fn process(&mut self, bridge: f32) -> f32 {
        self.age += 1;
        self.note_age += 1;
        if self.age & 15 == 0 {
            self.wander();
        }
        let force = self.exciter.process(self.contact);
        let out = self.resonator.process(force, bridge, self.releasing);
        self.contact = out.contact;
        let mut sound = (self.pickup).process(out.pickup + KNOCK * self.exciter.knock());

        if self.releasing {
            self.released = self.released.saturating_add(1);
            if let Some(left) = &mut self.fade {
                *left -= 1;
                if *left <= 0 {
                    (self.active, self.fade) = (false, None);
                    (self.join_offset, self.last) = (0.0, 0.0);
                    return 0.0;
                }
                sound *= 0.5 * (1.0 + (PI * (FADE - *left) as f32 / FADE as f32).cos());
            } else if self.released > 200
                && self.resonator.energy() < 0.00003
                && !self.exciter.is_active()
            {
                self.fade = Some(FADE);
            }
        }
        if self.join {
            self.join = false;
            self.join_offset = self.last - sound;
        }
        sound += self.join_offset;
        self.join_offset *= self.join_decay;
        if self.join_offset.abs() < 1.0e-6 {
            self.join_offset = 0.0;
        }
        self.last = sound;
        sound
    }

    /// Every 16 frames: a slow drift of ±0.8 cents, and the vibrato of the mod wheel or the key's pressure.
    fn wander(&mut self) {
        let turn = |hz: f64| (f64::consts::TAU * hz * 16.0 / self.fs) as f32;
        let advance = |phase: f32, step: f32| {
            let phase = phase + step;
            if phase >= TAU { phase - TAU } else { phase }
        };
        self.vibrato_phase = advance(self.vibrato_phase, turn(5.0));
        self.drift_phase = advance(self.drift_phase, turn(0.35));
        let pressed = match self.exciter.kind() {
            Exciter::Bow => 0.0,
            _ => self.pressure,
        };
        let vibrato = self.vibrato_phase.sin() * (0.018 * (self.mod_wheel + pressed).min(1.0));
        let drift = self.drift_phase.sin() * 0.00045;
        let ratio = self.bend * self.detune * (1.0 + drift + vibrato);
        self.resonator.set_bend(ratio);
        self.exciter.set_bend(ratio);
        self.pickup.flush();
        self.last = flush(self.last);
    }
}
