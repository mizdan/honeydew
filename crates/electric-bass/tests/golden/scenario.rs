/// Two seconds of preset `s`: a pluck, a hammer-on, a pull-off, a mute, and a pluck that is bent and shaken.
fn render(s: usize, block: usize) -> Vec<f32> {
    let mut engine = Engine::new(48_000.0);
    let settings = PRESETS[s].values().settings();
    engine.set(&settings);
    let key = 28 + s as u8;
    let mut out = Vec::new();
    let mut play = |engine: &mut Engine, until: usize| {
        while out.len() < until {
            let n = block.min(until - out.len());
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            engine.process(&mut l, &mut r);
            assert_eq!(l, r);
            out.extend(l);
        }
    };
    engine.note_on(key, 0.9);
    play(&mut engine, 24_000);
    engine.note_on(key + 3, 0.6);
    play(&mut engine, 38_400);
    engine.note_off(key + 3);
    play(&mut engine, 48_000);
    engine.note_off(key);
    play(&mut engine, 52_800);
    engine.note_on(key + 15, 0.5);
    play(&mut engine, 57_600);
    engine.set_mod_wheel(if s % 2 == 1 { 1.0 } else { 0.0 });
    engine.set_pitch_bend(0.5);
    play(&mut engine, 81_600);
    engine.note_off(key + 15);
    play(&mut engine, 96_000);
    out
}
