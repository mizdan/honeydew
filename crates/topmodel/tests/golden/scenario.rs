const BLOCK: usize = 64;

/// One second of scenario `s` at 48 kHz, left and right interleaved.
fn render(s: usize) -> Vec<f32> {
    let f = |n: usize| (s % n) as f32;
    let mut note = NoteSettings {
        exciter: [Exciter::Strike, Exciter::Pluck, Exciter::Bow, Exciter::Noise][s % 4],
        hardness: 0.3 + 0.1 * f(7),
        contact: 0.1 + 0.05 * f(5),
        decay: 0.5 + 0.4 * f(4),
        brightness: 0.3 + 0.1 * f(6),
        inharmonicity: 0.1 * f(9),
        pitch_drop: f(3),
        ..NoteSettings::default()
    };
    note.shape = [
        Shape::String,
        Shape::Tine,
        Shape::Bar,
        Shape::Membrane,
        Shape::Plate,
        Shape::Reed,
        Shape::SteelPan,
    ][s % 7];
    note.pickup = [
        Pickup::Magnetic,
        Pickup::Piezo,
        Pickup::Microphone,
        Pickup::Electrostatic,
        Pickup::DualCoil,
    ][s % 5];
    note.extras.object = [
        Object::None,
        Object::Rubber,
        Object::Bolt,
        Object::Screw,
        Object::Paper,
    ][s / 3 % 5];
    let morphs = s % 6 == 5;
    note.extras.morph = if morphs { 0.4 } else { 0.0 };
    let body = [
        Body::Off,
        Body::Guitar,
        Body::Soundboard,
        Body::Violin,
        Body::Tonebar,
        Body::DrumShell,
        Body::ReedBar,
        Body::Harp,
        Body::Marimba,
        Body::SteelDrum,
    ][s % 10];
    let preamp = [
        Preamp::Clean,
        Preamp::Tube,
        Preamp::Tape,
        Preamp::Transformer,
        Preamp::Diodes,
        Preamp::Germanium,
        Preamp::Console,
    ][s % 7];
    let keys = [0, 7, 16].map(|k| (36 + s * 5 % 48 + k) as u8);
    let velocity = 0.5 + 0.1 * f(5);

    let mut engine = Engine::new(48_000.0);
    engine.set_body(body, 0.7 + 0.2 * f(4), 0.6, 0.7);
    engine.set_preamp(preamp, 0.5, 0.6, 0.9);
    if s >= 36 {
        engine.set_playing(12.0, 0.02);
    }
    let (mut left, mut right) = (vec![0.0; 48_000], vec![0.0; 48_000]);
    let blocks = left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK));
    for (b, (left, right)) in blocks.enumerate() {
        match b {
            0 => {
                let chord = if s >= 36 { 3 } else { 1 };
                for &key in &keys[..chord] {
                    engine.note_on(key, velocity, &note);
                }
            }
            50 | 100 if s < 36 => engine.note_on(keys[b / 50], velocity, &note),
            300 => match s % 3 {
                0 => engine.set_pitch_bend(1.0),
                1 => engine.set_mod_wheel(0.7),
                _ => engine.set_pressure(0.5),
            },
            350 if morphs => engine.set_morph(0.8),
            380 if s % 4 == 3 => engine.set_sustain(1.0, 0.35),
            400 => {
                for key in keys {
                    engine.note_off(key, 0.35);
                }
            }
            450 => engine.note_on(keys[0], 0.8, &note),
            550 if s % 4 == 3 => engine.set_sustain(0.0, 0.35),
            600 => engine.note_off(keys[0], 0.35),
            _ => {}
        }
        engine.process(left, right, 0.8);
    }
    left.iter().zip(&right).flat_map(|(&l, &r)| [l, r]).collect()
}
