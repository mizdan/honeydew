//! What vibrates: a shape's modes, their pitch and decay, and what moves them while they sound (bends, the drop of a
//! hard strike, the damper, a morph to a second shape, an object fixed to the string).

use std::f32::consts::PI;

use crate::bank::{Bank, Constants};
use crate::object::LooseObject;
use crate::{Extras, MAX_MODES, NoteSettings, Object, Shape, tables, xorshift};

#[derive(Clone, Copy, Default)]
struct Mode {
    active: bool,
    freq: f32,
    detune: f32,
    /// Decay per sample of the two polarizations, now and with the damper lifted.
    r: f32,
    r2: f32,
    open_r: f32,
    open_r2: f32,
    exc: f32,
    pickup: f32,
    gain: f32,
}

/// The note's own values.
#[derive(Clone, Copy)]
struct Note {
    f0: f32,
    decay: f32,
    brightness: f32,
    inharmonicity: f32,
    contact: f32,
    pickup: f32,
    bloom: f32,
    material: f32,
}

/// One sample of the resonator.
#[derive(Clone, Copy)]
pub struct Output {
    pub pickup: f32,
    pub contact: f32,
}

#[derive(Clone)]
pub struct ResonatorModel {
    fs: f64,
    shape: Shape,
    note: Note,
    modes: [Mode; MAX_MODES],
    bank: Bank,
    /// Semitones left of the strike's pitch drop, and its decay per sample.
    drop: f32,
    drop_decay: f32,
    counter: u32,
    energy: f32,
    /// The widest mode's squared swing.
    widest: f32,
    /// A force acted since the last survey.
    driven: bool,
    bend_target: f32,
    bend: f32,
    stretch: f32,
    damper: f32,
    damper_factor: f32,
    extras: Extras,
    can_morph: bool,
    morph: f32,
    morph_target: f32,
    from: [Mode; MAX_MODES],
    to: [Mode; MAX_MODES],
    level: f32,
    rattle: f32,
    rattle_decay: f32,
    rattle_seed: u32,
    object: LooseObject,
    object_seed: u32,
    knock_back: f32,
}

/// Paper touches the string for this long after a swing, s.
const RATTLE_S: f64 = 0.05;
/// The swing is measured every so many samples, each time right before the stretch may read it.
const SURVEY: u32 = 8;
/// Below this squared swing a released note's is measured every sample: the end of the note hangs on a dip as short as
/// that, and a chord's level on how many notes sound.
const NEARLY_STILL: f32 = 1e-5;
/// What comes through the bridge below this wakes no mode. Far below hearing, as a mode in tune with it adds it up over
/// thousands of samples.
const FAINT: f32 = 1e-6;
/// The morph's time constant, s.
const MORPH_S: f64 = 0.025;
/// A bow feeds the string freely up to this squared swing, and not at all from the widest.
const FREE_SWING: f32 = 2.5 * 2.5;
const WIDEST_SWING: f32 = 4.5 * 4.5;

impl ResonatorModel {
    pub fn new(fs: f32) -> Self {
        let fs = f64::from(fs);
        Self {
            fs,
            shape: Shape::String,
            note: Note {
                f0: 440.0,
                decay: 2.0,
                brightness: 0.6,
                inharmonicity: 0.1,
                contact: 0.2,
                pickup: 0.8,
                bloom: 0.3,
                material: 0.5,
            },
            modes: Default::default(),
            bank: Bank::default(),
            drop: 0.0,
            drop_decay: 0.0,
            counter: 0,
            energy: 0.0,
            widest: 0.0,
            driven: false,
            bend_target: 1.0,
            bend: 1.0,
            stretch: 1.0,
            damper: 0.0,
            damper_factor: 1.0,
            extras: Extras::default(),
            can_morph: false,
            morph: 0.0,
            morph_target: 0.0,
            from: Default::default(),
            to: Default::default(),
            level: 1.0,
            rattle: 0.0,
            rattle_decay: (-1.0 / (RATTLE_S * fs)).exp() as f32,
            rattle_seed: 0x2545_f491,
            object: LooseObject::default(),
            object_seed: 0x51ed_270b,
            knock_back: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.drop = 0.0;
        self.counter = 0;
        (self.energy, self.widest) = (0.0, 0.0);
        (self.bend_target, self.bend, self.stretch) = (1.0, 1.0, 1.0);
        (self.rattle, self.knock_back) = (0.0, 0.0);
        self.object.reset();
    }

    pub fn energy(&self) -> f32 {
        self.energy
    }

    pub fn damper(&self) -> f32 {
        self.damper
    }

    /// Every note finds its bolt or screw sitting a little differently.
    pub fn set_seed(&mut self, seed: u32) {
        self.object_seed = seed;
    }

    /// Moves a sounding note between its two shapes.
    pub fn set_morph(&mut self, target: f32) {
        self.morph_target = target.clamp(0.0, 1.0);
    }

    pub fn set_bend(&mut self, factor: f32) {
        self.bend_target = factor.clamp(0.25, 4.0);
    }

    /// The same string struck again: the low modes keep moving, the felt takes most of the high ones.
    pub fn restrike(&mut self, high_modes: f32) {
        self.bank.damp(|i| match i {
            0 => 0.85,
            1..4 => 0.65,
            _ => high_modes,
        });
    }

    /// Takes `note` at `f0` Hz, struck at `contact` with `velocity`, and `bend` times its pitch from the start.
    pub fn configure(
        &mut self,
        f0: f32,
        note: &NoteSettings,
        contact: f32,
        velocity: f32,
        bend: f32,
    ) {
        self.extras = note.extras;
        self.shape = note.shape;
        self.note = Note {
            f0: f0.clamp(15.0, 18_000.0),
            decay: note.decay.clamp(0.02, 15.0),
            brightness: note.brightness.clamp(0.0, 1.0),
            inharmonicity: note.inharmonicity,
            contact: contact.clamp(0.02, 0.98),
            pickup: note.pickup_position.clamp(0.02, 0.98),
            bloom: note.bloom.clamp(0.0, 1.0),
            material: note.material.clamp(0.0, 1.0),
        };
        self.bend_target = bend.clamp(0.25, 4.0);
        self.bend = self.bend_target;

        // A hard strike tightens a skin: it starts high and drops.
        if matches!(self.shape, Shape::Membrane | Shape::SteelPan) || note.pitch_drop > 0.05 {
            self.drop = note.pitch_drop.clamp(0.0, 24.0) * (0.4 + 0.6 * velocity);
            let seconds = (note.pitch_drop_ms * 0.001).clamp(0.005, 0.6);
            self.drop_decay = (-1.0 / (f64::from(seconds) * self.fs)).exp() as f32;
        } else {
            (self.drop, self.drop_decay) = (0.0, 0.0);
        }
        if matches!(self.extras.object, Object::Bolt | Object::Screw) {
            let bolt = self.extras.object == Object::Bolt;
            let (fs, size) = (self.fs as f32, self.extras.amount);
            (self.object).prepare(fs, self.note.f0, bolt, size, self.object_seed);
        }
        self.counter = 0;
        (self.damper, self.damper_factor) = (0.0, 1.0);
        self.morph = self.extras.morph.clamp(0.0, 1.0);
        self.morph_target = self.morph;

        self.can_morph = self.extras.morph_to != self.shape;
        self.shape_modes(self.shape);
        if self.can_morph {
            self.from = self.modes;
            self.shape_modes(self.extras.morph_to);
            self.to = self.modes;
            self.apply_morph();
        } else {
            self.set_mode_count(self.modes.iter().filter(|m| m.active).count() as f32);
            self.prepare_modes();
            self.load();
        }
    }

    /// The damper: at `amount` 0 it is lifted, at 1 it rests on the string, which then rings `factor` as long.
    pub fn set_damper(&mut self, amount: f32, factor: f32) {
        // A grand's highest strings have none.
        if self.shape == Shape::String && self.note.f0 > 1396.0 {
            return;
        }
        self.damper = amount.clamp(0.0, 1.0);
        self.damper_factor = factor;
        self.apply_damper();
        self.load();
    }

    fn apply_damper(&mut self) {
        let factor = self.damper_factor.clamp(0.05, 1.0);
        for (i, m) in self.modes.iter_mut().enumerate() {
            // Felt takes the high modes first.
            let kept = (factor / (1.0 + 0.50 * i as f32)).clamp(0.02, 1.0);
            let exponent = 1.0 + self.damper * (1.0 / kept - 1.0);
            m.r = m.open_r.powf(exponent);
            m.r2 = m.open_r2.powf(exponent);
        }
    }

    /// The next sample: `force` at the contact point, `bridge` from the other strings.
    /// `released`: the key is up, and the note ends once [`Self::energy`] dips low enough.
    pub fn process(&mut self, mut force: f32, mut bridge: f32, released: bool) -> Output {
        self.counter = self.counter.wrapping_add(1);
        let (tick16, tick32) = (self.counter & 15 == 0, self.counter & 31 == 0);
        let mut retune = false;

        if self.drop > 0.005 {
            self.drop *= self.drop_decay;
            retune |= tick16;
        } else if self.drop > 0.0 {
            self.drop = 0.0;
            retune = true;
        }
        if (self.bend - self.bend_target).abs() > 0.00005 {
            self.bend += 0.0035 * (self.bend_target - self.bend);
            retune |= tick16;
        } else if self.bend != self.bend_target {
            self.bend = self.bend_target;
            retune = true;
        }
        // A wide swing stretches a string: loud notes start a little sharp.
        if tick32 && matches!(self.shape, Shape::String | Shape::Plate) {
            let stretch = 1.0 + (self.energy * 0.0012).clamp(0.0, 0.0035);
            if (stretch - self.stretch).abs() > 0.0001 {
                self.stretch = stretch;
                retune = true;
            }
        }
        if tick32 && self.can_morph && self.morph != self.morph_target {
            let step = 1.0 - (-32.0 / (MORPH_S * self.fs)).exp();
            self.morph += step as f32 * (self.morph_target - self.morph);
            if (self.morph - self.morph_target).abs() < 0.0005 {
                self.morph = self.morph_target;
            }
            self.apply_morph();
            retune = false;
        }
        if retune {
            self.tune();
        }

        // The further the string swings, the less a bow gives it: it settles at its widest swing.
        if self.widest > FREE_SWING {
            let room = ((WIDEST_SWING - self.widest) / (WIDEST_SWING - FREE_SWING)).clamp(0.0, 1.0);
            force *= room;
            bridge *= room;
        }
        force += self.knock_back;

        if force != 0.0 || bridge.abs() > FAINT {
            if !self.driven {
                self.bank.wake();
            }
            self.driven = true;
        }
        let out = self.bank.step(force, bridge, 0.50 + 0.50 * self.note.bloom);
        let ending = released && self.widest < NEARLY_STILL;
        if ending || self.counter % SURVEY == SURVEY - 1 {
            let survey = self.bank.survey(std::mem::take(&mut self.driven));
            (self.energy, self.widest) = (survey.energy, survey.widest);
        }
        let mut pickup = out.pickup * self.level;
        if self.extras.amount > 0.0 {
            match self.extras.object {
                Object::Paper => pickup = self.slap(pickup),
                Object::Bolt | Object::Screw => {
                    let (sound, push) = self.object.process(pickup, self.extras.amount);
                    pickup += sound;
                    self.knock_back = push;
                }
                Object::None | Object::Rubber => {}
            }
        }
        Output {
            pickup,
            contact: out.contact,
        }
    }

    /// Paper on the string: thrown off, it slaps back near the top of every swing.
    fn slap(&mut self, x: f32) -> f32 {
        let size = x.abs();
        self.rattle = if size > self.rattle {
            size
        } else {
            crate::flush(self.rattle * self.rattle_decay)
        };
        let over = x - self.rattle * (1.0 - 0.55 * self.extras.amount);
        if over <= 0.0 {
            return x;
        }
        let noise = 2.0 * xorshift(&mut self.rattle_seed) - 1.0;
        // A string that hardly moves doesn't lift it.
        let lively = self.rattle / (self.rattle + 0.01);
        x + lively * over * self.extras.amount * (1.4 * noise - 0.6)
    }

    /// Keeps the level even, however many modes sound.
    fn set_mode_count(&mut self, count: f32) {
        self.level = if count > 0.0 { 1.5 / count.sqrt() } else { 1.0 };
    }

    fn nyquist(&self) -> f32 {
        (self.fs * 0.48) as f32
    }

    /// Mixes the two shapes: pitches and decay times move in equal ratios, strengths in a straight line.
    fn apply_morph(&mut self) {
        let (nyquist, morph) = (self.nyquist(), self.morph);
        let mix = |a: f32, b: f32| a + morph * (b - a);
        let ratio = |a: f32, b: f32| a * (b / a).powf(morph);
        let decay = |a: f32, b: f32| (-ratio(-a.ln(), -b.ln())).exp();
        let mut count = 0.0;
        for (m, (&from, &to)) in self.modes.iter_mut().zip(self.from.iter().zip(&self.to)) {
            let (mut a, mut b) = (from, to);
            let one = |on: bool| if on { 1.0 } else { 0.0 };
            count += mix(one(a.active), one(b.active));
            if !a.active && !b.active {
                m.active = false;
                continue;
            }
            // Too high for one of the shapes: it fades instead of moving.
            if !a.active {
                a = b;
                (a.gain, a.pickup) = (0.0, 0.0);
            }
            if !b.active {
                b = a;
                (b.gain, b.pickup) = (0.0, 0.0);
            }
            m.freq = ratio(a.freq, b.freq);
            m.detune = mix(a.detune, b.detune);
            m.open_r = decay(a.open_r, b.open_r);
            m.open_r2 = decay(a.open_r2, b.open_r2);
            (m.r, m.r2) = (m.open_r, m.open_r2);
            m.exc = mix(a.exc, b.exc);
            m.pickup = mix(a.pickup, b.pickup);
            m.gain = mix(a.gain, b.gain);
            m.active = m.freq < nyquist;
        }
        self.set_mode_count(count);
        self.prepare_modes();
        if self.damper > 0.0 {
            self.apply_damper();
        }
        self.load();
    }

    /// The object's weight on each mode, as far as the mode moves where it sits.
    fn prepare_modes(&mut self) {
        if self.extras.object == Object::None || self.extras.amount <= 0.0 {
            return;
        }
        let nyquist = self.nyquist();
        let amount = self.extras.amount.clamp(0.0, 1.0);
        let place = self.extras.position.clamp(0.02, 0.5);
        for (i, m) in self.modes.iter_mut().enumerate().filter(|(_, m)| m.active) {
            let motion = ((i + 1) as f32 * PI * place).sin();
            let share = motion * motion * amount;
            let (stretch, loss) = match self.extras.object {
                Object::Rubber => (1.0, 1.0 + 45.0 * share * amount),
                Object::Bolt => (1.0 / (1.0 + 1.2 * share).sqrt(), 1.0 + 2.0 * share),
                Object::Screw => ((1.0 + 0.8 * share).sqrt(), 1.0 + 5.0 * share),
                Object::Paper => (1.0, 1.0 + 4.0 * share),
                Object::None => (1.0, 1.0),
            };
            m.freq *= stretch;
            m.detune *= stretch;
            m.open_r = m.open_r.powf(loss).max(0.1);
            m.open_r2 = m.open_r2.powf(loss).max(0.1);
            (m.r, m.r2) = (m.open_r, m.open_r2);
            m.active = m.freq < nyquist;
        }
    }

    /// Sets the modes of `shape` for the note.
    fn shape_modes(&mut self, shape: Shape) {
        let (nyquist, fs, note) = (self.nyquist(), self.fs, self.note);
        for (i, m) in self.modes.iter_mut().enumerate() {
            let freq = note.f0 * mode_ratio(shape, i, &note);
            m.active = (10.0..nyquist).contains(&freq);
            if !m.active {
                continue;
            }
            m.freq = freq;
            let n = i as f32;
            // The twin is a little sharp: they beat.
            let cents = note.bloom
                * match shape {
                    Shape::String => 0.85 + 0.12 * n,
                    Shape::Reed => 0.40 + 0.08 * n,
                    _ => 1.10 + 0.12 * n,
                };
            m.detune = freq * ((cents / 1200.0).exp2() - 1.0);

            let rate = 6.907755 / (f64::from(mode_decay(shape, i, &note)) * fs);
            let (first, second) = match shape {
                // Three strings on one bridge: a quick first decay, then a long one.
                Shape::String => (1.30, 0.55),
                Shape::Reed => (1.02, 0.96),
                Shape::SteelPan => (0.95, 0.88),
                _ => (1.0, 1.03),
            };
            m.open_r = (-rate * first).exp().clamp(0.1, 0.99995) as f32;
            m.open_r2 = (-rate * second).exp().clamp(0.1, 0.99995) as f32;
            (m.r, m.r2) = (m.open_r, m.open_r2);
            (m.exc, m.pickup) = mode_coupling(shape, i, &note);
            m.gain = mode_gain(shape, i, m.exc, &note);
        }
    }

    /// Hands the modes to the bank.
    fn load(&mut self) {
        let modes = &self.modes;
        self.bank.load(|i| {
            let m = &modes[i];
            Constants {
                active: m.active,
                freq: m.freq,
                freq2: m.freq + m.detune,
                r: m.r,
                r2: m.r2,
                exc: m.exc,
                pickup: m.pickup,
                gain: m.gain,
            }
        });
        self.tune();
    }

    fn tune(&mut self) {
        let drop = if self.drop > 0.0 {
            (self.drop / 12.0).exp2()
        } else {
            1.0
        };
        let ratio = drop * self.bend * self.stretch;
        self.bank.tune(ratio, self.nyquist(), self.fs as f32);
    }
}

/// Mode `i`'s frequency over the fundamental.
fn mode_ratio(shape: Shape, i: usize, note: &Note) -> f32 {
    let (n, inharmonicity) = (i as f32, note.inharmonicity);
    let stiff = |b: f32| {
        let k = n + 1.0;
        k * (1.0 + b.max(0.0) * k * k).sqrt()
    };
    let spread = |amount: f32| 1.0 + (inharmonicity - 0.5) * amount;
    match shape {
        Shape::String => {
            // Short treble strings are stiffer.
            let pitch = (note.f0 / 261.63).powf(0.65).clamp(0.35, 4.5);
            stiff(inharmonicity * 0.00060 * pitch)
        }
        Shape::Reed => stiff(inharmonicity * 0.00025),
        Shape::Tine => {
            tables::TINE[i]
                * match i {
                    0 => 1.0,
                    4 | 7 => spread(0.12),
                    _ => 1.0 + inharmonicity * 0.0004 * n * n,
                }
        }
        Shape::Bar => tables::BAR[i] * spread(0.15 * n),
        Shape::Membrane => tables::MEMBRANE[i],
        Shape::Plate => tables::PLATE[i] * spread(0.25 * n),
        Shape::SteelPan => {
            tables::STEEL_PAN[i]
                * match i {
                    0 => 1.0,
                    1 | 2 => spread(0.04),
                    _ => spread(0.12 * n),
                }
        }
    }
}

/// Mode `i`'s seconds to −60 dB.
fn mode_decay(shape: Shape, i: usize, note: &Note) -> f32 {
    let (n, material) = (i as f32, note.material);
    let weight = match (shape, i) {
        // The tine's bell fades in 45 to 80 ms.
        (Shape::Tine, 4 | 7) => return 0.045 + 0.035 * (1.0 - material),
        (Shape::Tine, 0) => return note.decay,
        (Shape::Tine, 1) => return note.decay * 0.85,
        (Shape::Tine, _) => 1.0 + (0.45 + 1.5 * material) * (n * n),
        (Shape::Bar, 1) => 2.4,
        (Shape::Bar, 2..) => 6.0 + (6.0 + 14.0 * material) * (n * n),
        (Shape::Reed, _) => 1.0 + (0.22 + 0.65 * material) * n,
        (Shape::SteelPan, 0..=2) => 1.0 + 0.15 * n,
        (Shape::SteelPan, _) => 1.2 + (0.20 + 0.60 * material) * n,
        _ => tables::DAMPING[i],
    };
    let loss = (1.0 - note.brightness) * (weight - 1.0) * 0.85;
    (note.decay / (1.0 + loss)).max(0.004)
}

/// How strongly mode `i` moves where it is struck, and where it is picked up.
fn mode_coupling(shape: Shape, i: usize, note: &Note) -> (f32, f32) {
    if shape == Shape::Tine {
        // Struck near its tip and picked up at it.
        let bell = 0.5 + 0.5 * note.brightness;
        return match i {
            0 => (1.0, 1.0),
            1 => (0.70, 0.65),
            2 => (0.45, 0.32),
            3 => (0.25, 0.16),
            4 => (0.45 * bell, 0.35),
            7 => (0.25 * bell, 0.20),
            _ => {
                let fall = 1.0 / (1.0 + 0.45 * i as f32);
                (fall * 0.20, fall * 0.15)
            }
        };
    }
    // Never quite 0, at a node either.
    let at = |place: f32| {
        let motion = ((i + 1) as f32 * PI * place).sin();
        match motion.abs() < 0.05 {
            true if motion >= 0.0 => 0.05,
            true => -0.05,
            false => motion,
        }
    };
    (at(note.contact), at(note.pickup))
}

/// How much of the force mode `i` takes up, coupled to it by `exc`.
fn mode_gain(shape: Shape, i: usize, exc: f32, note: &Note) -> f32 {
    let (base, falloff) = match shape {
        Shape::String => (0.065, 0.38),
        Shape::Tine => (0.075, 0.18),
        Shape::Reed => (0.068, 0.38),
        Shape::Bar => (0.042, 0.55),
        Shape::SteelPan => (0.052, 0.22),
        Shape::Membrane | Shape::Plate => (0.045, 0.30),
    };
    let gain = base * (1.0 / (1.0 + falloff * i as f32));
    match (shape, i) {
        // Struck near its end a string's fundamental hardly moves: make up for it.
        (Shape::String, 0) => gain * (1.0 / exc.abs().max(0.28)).min(3.2),
        (Shape::String, 1) => gain * 1.35,
        (Shape::Tine, 4 | 7) => base * (0.75 + 0.45 * note.material),
        // A reed's odd harmonics are its hollow sound.
        (Shape::Reed, _) => gain * if i % 2 == 0 { 1.38 } else { 0.38 },
        _ => gain,
    }
}
