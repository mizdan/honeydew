//! TopModel's sound engine: a physical modelling synthesizer by mtyas (<https://github.com/mtyas/TopModel>, commit
//! 805bfd5, GPL 3.0), ported from C++ to Rust.
//!
//! An [exciter](exciter) (hammer, pick, bow or a scatter of grains) drives a [resonator](resonator) of up to 32
//! vibrating modes, heard through a [pickup](pickup). The [`Engine`] sums the voices, couples them through the bridge
//! and passes them through a [body](body) and a [preamp](preamp).
//!
//! Not ported: MPE, the audio input that drives the strings, recorded bodies, the chorus and the reverb.
//!
//! What differs from the C++, none of it meant to be heard:
//! - The modes run in lanes ([`bank`]), so their sums round differently.
//! - What a mode bank only has to know now and then (its swing, broken modes) is measured every 8 samples, and modes that
//!   fell below −100 dB rest until a force moves them again.
//! - The pickups' tanh and the bow's sines are fast approximations.
//! - No flush-to-zero mode is assumed: decaying states are flushed to 0 before they turn subnormal.
//! - A silent engine rests ([`Engine::process`]).

mod bank;
mod body;
mod engine;
mod exciter;
mod object;
mod pickup;
mod preamp;
mod resonator;
mod tables;
mod voice;

pub use engine::Engine;

/// The most modes a resonator has.
pub const MAX_MODES: usize = 32;
/// The most voices an engine plays.
pub const MAX_VOICES: usize = 16;

/// What sets the resonator moving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Exciter {
    /// A felt, rubber or wooden hammer.
    #[default]
    Strike,
    /// A pick or a fingernail.
    Pluck,
    /// A bow: it feeds the resonator for as long as the key is held.
    Bow,
    /// A scatter of small grains (a brush, a scrape).
    Noise,
}

/// What vibrates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    String,
    /// A tine on a tonebar.
    Tine,
    /// A tuned bar (marimba, vibraphone).
    Bar,
    /// A drum skin.
    Membrane,
    /// A metal plate (bell, gong).
    Plate,
    Reed,
    SteelPan,
}

/// What carries the resonator's movement to the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pickup {
    #[default]
    Magnetic,
    Piezo,
    Microphone,
    Electrostatic,
    DualCoil,
}

/// The body the voices sound through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    Off,
    #[default]
    Guitar,
    Soundboard,
    /// A violin, or a cello from size 1.25.
    Violin,
    Tonebar,
    DrumShell,
    ReedBar,
    Harp,
    Marimba,
    SteelDrum,
}

/// The preamp's character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preamp {
    #[default]
    Clean,
    Tube,
    Tape,
    Transformer,
    Diodes,
    Germanium,
    Console,
}

/// An object fixed to the string or bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Object {
    #[default]
    None,
    Rubber,
    Bolt,
    Screw,
    Paper,
}

/// A second shape to move to, and an object fixed to the resonator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extras {
    pub morph_to: Shape,
    /// 0: the note's own shape; 1: `morph_to`.
    pub morph: f32,
    pub object: Object,
    /// How big the object is, 0..=1.
    pub amount: f32,
    /// Where it sits along the length, 0.02..=0.5.
    pub position: f32,
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            morph_to: Shape::Plate,
            morph: 0.0,
            object: Object::None,
            amount: 0.5,
            position: 0.14,
        }
    }
}

/// The sound of a note, as the knobs are when it is struck. The unnamed units are 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSettings {
    pub exciter: Exciter,
    pub hardness: f32,
    pub contact: f32,
    pub stiffness: f32,
    pub bow_speed: f32,
    pub bow_force: f32,
    pub click: f32,
    pub grit: f32,
    pub density: f32,
    /// How long the grains scatter, ms.
    pub scatter_ms: f32,
    pub shape: Shape,
    /// Seconds to −60 dB.
    pub decay: f32,
    pub brightness: f32,
    pub inharmonicity: f32,
    pub pickup_position: f32,
    /// Semitones a hard strike starts above its pitch.
    pub pitch_drop: f32,
    pub pitch_drop_ms: f32,
    pub bloom: f32,
    pub material: f32,
    pub pickup: Pickup,
    pub pickup_drive: f32,
    pub pickup_tone: f32,
    pub extras: Extras,
}

impl Default for NoteSettings {
    fn default() -> Self {
        Self {
            exciter: Exciter::Strike,
            hardness: 0.5,
            contact: 0.2,
            stiffness: 0.5,
            bow_speed: 0.5,
            bow_force: 0.5,
            click: 0.35,
            grit: 0.35,
            density: 0.6,
            scatter_ms: 25.0,
            shape: Shape::String,
            decay: 3.0,
            brightness: 0.65,
            inharmonicity: 0.1,
            pickup_position: 0.85,
            pitch_drop: 7.0,
            pitch_drop_ms: 60.0,
            bloom: 0.3,
            material: 0.5,
            pickup: Pickup::Magnetic,
            pickup_drive: 0.3,
            pickup_tone: 0.6,
            extras: Extras::default(),
        }
    }
}

/// `x`, or 0 once it is far below hearing: a decay toward 0 otherwise ends in subnormal floats, which never reach 0 and
/// cost the audio thread up to 100× per operation.
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// a · b + c, fused where that is one instruction (elsewhere it is a slow library call).
#[inline(always)]
fn mul_add(a: f32, b: f32, c: f32) -> f32 {
    if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
        a.mul_add(b, c)
    } else {
        a * b + c
    }
}

/// tanh to about 1e-4, much faster than the library's.
#[inline(always)]
fn tanh(x: f32) -> f32 {
    let x = x.clamp(-4.9, 4.9);
    let z = x * x;
    let over = 135_135.0 + z * (17_325.0 + z * (378.0 + z));
    let under = 135_135.0 + z * (62_370.0 + z * (3150.0 + z * 28.0));
    x * over / under
}

/// sin for 0..=2π to about 5e-6, much faster than the library's.
#[inline(always)]
fn sin(x: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let x = PI - x;
    let x = if x > FRAC_PI_2 {
        PI - x
    } else if x < -FRAC_PI_2 {
        -PI - x
    } else {
        x
    };
    let z = x * x;
    let tail = 8.333_333e-3 + z * (-1.984_127e-4 + z * 2.755_732e-6);
    x + x * z * (-1.666_666_7e-1 + z * tail)
}

/// One step of xorshift32, and its low 24 bits as 0..1.
fn xorshift(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed & 0x00ff_ffff) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fast_functions_match_the_library_ones() {
        for i in 0..=100_000 {
            let at = i as f32 / 100_000.0;
            let turn = at * std::f32::consts::TAU;
            assert!((super::sin(turn) - turn.sin()).abs() < 5e-6, "sin {turn}");
            for x in [at * 20.0, at * -20.0] {
                assert!((super::tanh(x) - x.tanh()).abs() < 2e-4, "tanh {x}");
            }
        }
    }
}
