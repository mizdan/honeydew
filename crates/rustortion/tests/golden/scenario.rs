/// Two seconds of guitar-like chords: decaying strings with a pick's noise, four strokes, the last one damped.
fn guitar() -> Vec<f32> {
    let mut out = vec![0.0f64; 96_000];
    let mut noise = 1u32;
    for (stroke, (at, notes, level)) in [
        (0, &[110.0, 164.81, 220.0][..], 0.8),
        (30_000, &[82.41, 123.47][..], 1.0),
        (54_000, &[329.63][..], 0.6),
        (72_000, &[98.0, 146.83, 196.0][..], 0.9),
    ]
    .into_iter()
    .enumerate()
    {
        let fall = if stroke == 3 { 0.08 } else { 0.6 };
        for (i, x) in out[at..].iter_mut().enumerate() {
            let t = i as f64 / 48_000.0;
            for &hz in notes {
                for h in 1..=12 {
                    let h = f64::from(h);
                    let decay = (-t / fall * (1.0 + 0.3 * h)).exp();
                    *x += 0.12 * level / h * decay * (std::f64::consts::TAU * hz * h * t).sin();
                }
            }
            if i < 480 {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = f64::from(noise >> 16) / 32_768.0 - 1.0;
                *x += 0.05 * level * hiss * (1.0 - i as f64 / 480.0);
            }
        }
    }
    out.into_iter().map(|x| x as f32).collect()
}
