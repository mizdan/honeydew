//! The port against the C++ it comes from: every preset through every kind of stroke. `GOLDEN` is the RMS of each
//! quarter second as Noteahead's own string and filters (commit 90c01de, g++ 64-bit) render it.

use honeydew_electric_bass::engine::Engine;
use honeydew_electric_bass::presets::PRESETS;

include!("scenario.rs");

#[test]
fn every_preset_sounds_like_the_original() {
    assert_eq!(PRESETS.len(), GOLDEN.len());
    for (s, golden) in GOLDEN.iter().enumerate() {
        let sound = render(s, 256);
        for (q, (part, &want)) in sound.chunks(sound.len() / 8).zip(golden).enumerate() {
            let sum: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
            let rms = (sum / part.len() as f64).sqrt();
            let close = (rms - want).abs() <= 0.005 * want + 1e-5;
            let name = PRESETS[s].name;
            assert!(close, "{name}, quarter {q}: {rms:.6}, not {want:.6}");
        }
    }
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    assert_eq!(render(3, 256), render(3, 7));
    assert_eq!(render(10, 1024), render(10, 1));
}

#[rustfmt::skip]
const GOLDEN: [[f64; 8]; 13] = [
    [0.078850, 0.065311, 0.058171, 0.048956, 0.023211, 0.023551, 0.017780, 0.000043],
    [0.078591, 0.066019, 0.056253, 0.048588, 0.022256, 0.024290, 0.018655, 0.000046],
    [0.086694, 0.068268, 0.062312, 0.045211, 0.027303, 0.026536, 0.017981, 0.000049],
    [0.076707, 0.049899, 0.035154, 0.032574, 0.024687, 0.020719, 0.011753, 0.000001],
    [0.046474, 0.036391, 0.035626, 0.029228, 0.012314, 0.012294, 0.008942, 0.000016],
    [0.067996, 0.055854, 0.046180, 0.040043, 0.021127, 0.022093, 0.016665, 0.000034],
    [0.075962, 0.063042, 0.052615, 0.050341, 0.024359, 0.024319, 0.018151, 0.000033],
    [0.060511, 0.018306, 0.013448, 0.013001, 0.021121, 0.010134, 0.002791, 0.000001],
    [0.070813, 0.057227, 0.045547, 0.042868, 0.023015, 0.024123, 0.017996, 0.000029],
    [0.072032, 0.046697, 0.030589, 0.018527, 0.024130, 0.020572, 0.011896, 0.000002],
    [0.042429, 0.030995, 0.025479, 0.024123, 0.012893, 0.013371, 0.009949, 0.000002],
    [0.052479, 0.042356, 0.040189, 0.035184, 0.016552, 0.017844, 0.014003, 0.000017],
    [0.096956, 0.082154, 0.069291, 0.056580, 0.035857, 0.038709, 0.029320, 0.000036],
];
