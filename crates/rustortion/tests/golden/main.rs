//! The port against Rustortion itself. `GOLDEN` is the RMS of each quarter second as the original's own stages
//! (commit fcd4f36, without oversampling or a cabinet) play each preset, in the port's order, its Level stages left
//! out: they are in the port's Volume.

use honeydew_rustortion::engine::Engine;
use honeydew_rustortion::presets::PRESETS;
use honeydew_rustortion::settings::P;

include!("scenario.rs");

/// Preset `s` without its cabinet and volume, oversampled `1 << quality` times.
fn render(s: usize, quality: i32, block: usize) -> Vec<f32> {
    let mut v = PRESETS[s].values();
    for (p, value) in [(P::Quality, quality), (P::Cabinet, 0), (P::Volume, 0)] {
        v.0[p as usize] = value;
    }
    let mut engine = Engine::new(48_000.0);
    engine.set(&v.settings());
    let mut left = guitar();
    let mut right = left.clone();
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        engine.process(l, r);
    }
    assert_eq!(left, right);
    left
}

#[test]
fn every_preset_sounds_like_the_original() {
    assert_eq!(PRESETS.len(), GOLDEN.len());
    for (s, golden) in GOLDEN.iter().enumerate() {
        // Oversampling takes away false tones, which hardly show in the level.
        for (quality, tolerance) in [(0, 0.002), (2, 0.02)] {
            let sound = render(s, quality, 256);
            for (q, (part, &want)) in sound.chunks(12_000).zip(golden).enumerate() {
                let sum: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
                let rms = (sum / part.len() as f64).sqrt();
                let close = (rms - want).abs() <= tolerance * want + 1e-5;
                let name = PRESETS[s].name;
                assert!(
                    close,
                    "{name} {quality}, quarter {q}: {rms:.6}, not {want:.6}"
                );
            }
        }
    }
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    for s in [1, 4, 6] {
        let (a, b) = (render(s, 1, 256), render(s, 1, 64));
        assert_eq!(a, b, "{}", PRESETS[s].name);
        let c = render(s, 1, 1);
        let off = a
            .iter()
            .zip(&c)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(off < 1e-3, "{}: {off}", PRESETS[s].name);
    }
}

#[rustfmt::skip]
const GOLDEN: [[f64; 8]; 9] = [
    [0.672284, 0.680294, 0.665589, 0.660049, 0.676580, 0.682217, 0.683146, 0.682327],
    [0.115968, 0.083696, 0.086010, 0.068296, 0.105853, 0.097601, 0.069686, 0.029695],
    [0.553185, 0.538572, 0.534086, 0.516040, 0.524083, 0.526117, 0.556617, 0.553586],
    [0.321002, 0.317617, 0.304665, 0.303320, 0.323632, 0.326197, 0.279672, 0.211945],
    [1.078135, 1.089539, 1.019947, 0.910029, 1.025527, 1.136351, 1.084788, 1.136324],
    [0.218604, 0.183371, 0.191489, 0.181248, 0.181802, 0.147868, 0.125027, 0.025304],
    [0.220838, 0.196461, 0.188483, 0.187874, 0.213492, 0.234342, 0.217800, 0.229230],
    [0.696914, 0.700713, 0.691145, 0.678646, 0.690515, 0.699453, 0.704201, 0.704033],
    [0.953271, 0.958167, 0.937973, 0.930393, 0.950678, 0.956923, 0.951851, 0.942895],
];
