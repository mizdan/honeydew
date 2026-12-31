//! What a host relies on, whatever the sound: finite and bounded output, no allocation on the audio thread, the same
//! result for every block size, stuck-free pedals, and rest when silent.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use honeydew_topmodel::{Body, Engine, Exciter, NoteSettings, Object, Pickup, Preamp, Shape};

struct Counting;

thread_local!(static ALLOCATIONS: Cell<usize> = const { Cell::new(0) });

// SAFETY: hands every call on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const EXCITERS: [Exciter; 4] = [
    Exciter::Strike,
    Exciter::Pluck,
    Exciter::Bow,
    Exciter::Noise,
];
const SHAPES: [Shape; 7] = [
    Shape::String,
    Shape::Tine,
    Shape::Bar,
    Shape::Membrane,
    Shape::Plate,
    Shape::Reed,
    Shape::SteelPan,
];
const PICKUPS: [Pickup; 5] = [
    Pickup::Magnetic,
    Pickup::Piezo,
    Pickup::Microphone,
    Pickup::Electrostatic,
    Pickup::DualCoil,
];
const OBJECTS: [Object; 5] = [
    Object::None,
    Object::Rubber,
    Object::Bolt,
    Object::Screw,
    Object::Paper,
];
const PREAMPS: [Preamp; 7] = [
    Preamp::Clean,
    Preamp::Tube,
    Preamp::Tape,
    Preamp::Transformer,
    Preamp::Diodes,
    Preamp::Germanium,
    Preamp::Console,
];

fn render(engine: &mut Engine, frames: usize, block: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames];
    let mut right = vec![0.0; block];
    for left in out.chunks_mut(block) {
        engine.process(left, &mut right[..left.len()], 0.8);
    }
    out
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |a, x| a.max(x.abs()))
}

#[test]
fn any_setting_at_any_rate_stays_finite_and_bounded() {
    let mut seed = 1u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    for i in 0..120 {
        let mut engine = Engine::new([8_000.0, 22_050.0, 44_100.0, 48_000.0, 192_000.0][i % 5]);
        // Every third at the ends of the knobs, some past them.
        let mut knob = || match i % 3 {
            0 => (random() * 2.99).floor() - 0.5,
            _ => random(),
        };
        let mut note = NoteSettings {
            exciter: EXCITERS[i % 4],
            shape: SHAPES[i % 7],
            pickup: PICKUPS[i % 5],
            hardness: knob(),
            contact: knob(),
            stiffness: knob(),
            bow_speed: knob(),
            bow_force: knob(),
            click: knob(),
            grit: knob(),
            density: knob(),
            scatter_ms: knob() * 150.0,
            decay: knob() * 15.0,
            brightness: knob(),
            inharmonicity: knob(),
            pickup_position: knob(),
            pitch_drop: knob() * 24.0,
            pitch_drop_ms: knob() * 600.0,
            bloom: knob(),
            material: knob(),
            pickup_drive: knob(),
            pickup_tone: knob(),
            ..NoteSettings::default()
        };
        note.extras.object = OBJECTS[i / 7 % 5];
        note.extras.morph = knob();
        note.extras.amount = knob();
        engine.set_preamp(PREAMPS[i / 3 % 7], knob(), knob(), 2.0);
        engine.set_body(Body::Soundboard, knob() * 2.0, knob(), knob());
        for key in [0, 24, 60, 127] {
            engine.note_on(key, 1.0, &note);
        }
        let first = render(&mut engine, 3000, 256);
        engine.set_pitch_bend(24.0);
        engine.set_morph(knob());
        engine.set_sustain(1.0, 0.0);
        let second = render(&mut engine, 3000, 256);
        for x in first.iter().chain(&second) {
            assert!(x.is_finite() && x.abs() <= 1.0, "setting {i}: {x}");
        }
    }
}

#[test]
fn nothing_allocates_after_it_is_built() {
    let mut engine = Engine::new(48_000.0);
    let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
    let before = ALLOCATIONS.with(Cell::get);
    engine.set_playing(15.0, 0.01);
    for (i, &object) in OBJECTS.iter().enumerate() {
        let mut note = NoteSettings {
            exciter: EXCITERS[i % 4],
            shape: SHAPES[i],
            pickup: PICKUPS[i],
            ..NoteSettings::default()
        };
        note.extras.object = object;
        engine.set_preamp(PREAMPS[i], 0.5, 0.5, 1.0);
        engine.set_body(Body::Violin, 1.3, 0.5, 0.5);
        for key in 40..60 {
            engine.note_on(key, 0.8, &note);
        }
        for _ in 0..20 {
            engine.process(&mut left, &mut right, 1.0);
        }
        engine.set_sustain(1.0, 0.3);
        engine.note_off(50, 0.3);
        engine.set_sustain(0.0, 0.3);
        engine.all_notes_off(0.3);
    }
    engine.reset();
    assert_eq!(ALLOCATIONS.with(Cell::get), before);
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    let play = |block| {
        let mut engine = Engine::new(48_000.0);
        engine.set_playing(20.0, 0.015);
        engine.set_preamp(Preamp::Germanium, 0.6, 0.5, 1.0);
        for key in [45, 52, 57] {
            engine.note_on(key, 0.7, &NoteSettings::default());
        }
        render(&mut engine, 9600, block)
    };
    let whole = play(9600);
    assert!(peak(&whole) > 0.01);
    assert_eq!(whole, play(64));
    assert_eq!(whole, play(37));
}

#[test]
fn a_strummed_chord_sounds_whole_however_soon_its_keys_go_up() {
    let mut engine = Engine::new(48_000.0);
    engine.set_playing(0.0, 0.02);
    for key in [40, 47, 52, 56] {
        engine.note_on(key, 0.8, &NoteSettings::default());
    }
    assert_eq!(engine.active_voices(), 1);
    render(&mut engine, 480, 64);
    for key in [40, 47, 52, 56] {
        engine.note_off(key, 0.35);
    }
    render(&mut engine, 2880, 64);
    assert_eq!(engine.active_voices(), 4);
    // Struck apart from the chord, the next note doesn't strand the waiting ones.
    engine.reset();
    for key in [40, 47, 52, 56, 59, 63] {
        engine.note_on(key, 0.8, &NoteSettings::default());
    }
    render(&mut engine, 2400, 64);
    engine.note_on(70, 0.8, &NoteSettings::default());
    render(&mut engine, 4800, 64);
    assert_eq!(engine.active_voices(), 7);
}

#[test]
fn the_pedal_holds_released_keys_and_lets_them_go() {
    let short = NoteSettings {
        decay: 15.0,
        ..NoteSettings::default()
    };
    let mut engine = Engine::new(48_000.0);
    engine.set_sustain(1.0, 0.1);
    engine.note_on(50, 0.8, &short);
    engine.note_off(50, 0.1);
    let held = peak(&render(&mut engine, 48_000, 256)[24_000..]);
    engine.set_sustain(0.0, 0.1);
    let let_go = peak(&render(&mut engine, 48_000, 256)[24_000..]);
    assert!(held > 0.01 && let_go < held * 0.1, "{held} {let_go}");
}

#[test]
fn a_silent_engine_rests_and_wakes() {
    let mut engine = Engine::new(48_000.0);
    engine.note_on(60, 0.8, &NoteSettings::default());
    let fresh = render(&mut engine, 4800, 256);
    engine.note_off(60, 0.05);
    render(&mut engine, 5 * 48_000, 256);
    assert_eq!(engine.active_voices(), 0);
    let (mut left, mut right) = ([0.25; 256], [0.25; 256]);
    engine.process(&mut left, &mut right, 1.0);
    assert_eq!(left, [0.25; 256]);
    engine.note_on(60, 0.8, &NoteSettings::default());
    let woken = peak(&render(&mut engine, 4800, 256));
    assert!((woken / peak(&fresh) - 1.0).abs() < 0.2);
}

#[test]
fn polyphony_is_kept_and_the_voices_above_it_stop() {
    let mut engine = Engine::new(48_000.0);
    for key in 30..60 {
        engine.note_on(key, 0.5, &NoteSettings::default());
    }
    assert_eq!(engine.active_voices(), 16);
    engine.set_polyphony(6);
    assert_eq!(engine.active_voices(), 6);
    engine.note_on(80, 0.5, &NoteSettings::default());
    assert_eq!(engine.active_voices(), 6);
}
