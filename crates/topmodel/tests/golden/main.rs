//! The port against the C++ it comes from: 40 scenarios that between them take every exciter, shape, pickup, body,
//! preamp and object, a morph, bends, pedals, strums and rolls. `GOLDEN` is the RMS of each quarter second as the
//! original renders it (TopModel 805bfd5, g++ 64-bit, flush-to-zero on, without its chorus and reverb).

use honeydew_topmodel::{Body, Engine, Exciter, NoteSettings, Object, Pickup, Preamp, Shape};

include!("scenario.rs");

const TOLERANCE: f64 = 0.02;
/// A bolt's bounces are chaotic: the last bit of a sine decides where it lands a few bounces on, so only its loudness
/// can be compared.
const BOLT_TOLERANCE: f64 = 0.5;

#[test]
fn every_scenario_sounds_like_the_original() {
    for (s, golden) in GOLDEN.iter().enumerate() {
        let sound = render(s);
        let bolt = s / 3 % 5 == 2;
        let tolerance = if bolt { BOLT_TOLERANCE } else { TOLERANCE };
        for (q, (part, &want)) in sound.chunks(sound.len() / 4).zip(golden).enumerate() {
            let sum: f64 = part.iter().map(|&x| f64::from(x).powi(2)).sum();
            let rms = (sum / part.len() as f64).sqrt();
            let close = (rms - want).abs() <= tolerance * want + 1e-5;
            assert!(close, "scenario {s}, quarter {q}: {rms:.6}, not {want:.6}");
        }
    }
}

#[rustfmt::skip]
const GOLDEN: [[f64; 4]; 40] = [
    [0.079387, 0.006466, 0.049431, 0.011085],
    [0.180511, 0.059337, 0.114162, 0.042252],
    [0.024712, 0.059521, 0.059433, 0.028585],
    [0.015814, 0.000554, 0.012005, 0.002874],
    [0.094388, 0.000171, 0.061846, 0.000159],
    [0.048433, 0.000489, 0.050787, 0.001736],
    [0.068037, 0.058486, 0.030004, 0.015931],
    [0.170624, 0.050516, 0.072914, 0.025477],
    [0.163956, 0.024928, 0.131627, 0.035902],
    [0.076668, 0.006098, 0.027707, 0.005232],
    [0.030050, 0.020121, 0.028036, 0.017923],
    [0.049913, 0.007301, 0.026735, 0.005504],
    [0.082328, 0.004365, 0.075147, 0.004738],
    [0.189648, 0.023270, 0.108007, 0.013570],
    [0.047228, 0.114494, 0.137973, 0.036835],
    [0.120728, 0.039830, 0.056041, 0.029866],
    [0.026619, 0.002056, 0.027099, 0.002562],
    [0.089279, 0.013951, 0.056021, 0.020646],
    [0.231567, 0.233766, 0.164367, 0.019101],
    [0.035625, 0.005813, 0.023390, 0.004773],
    [0.036449, 0.000052, 0.036449, 0.000071],
    [0.084343, 0.022318, 0.052031, 0.012751],
    [0.155602, 0.086908, 0.110283, 0.067874],
    [0.057476, 0.044257, 0.022702, 0.012872],
    [0.073928, 0.001773, 0.050973, 0.001572],
    [0.091953, 0.006830, 0.079426, 0.011640],
    [0.016177, 0.010189, 0.016354, 0.012282],
    [0.038302, 0.005222, 0.019419, 0.003764],
    [0.045269, 0.001987, 0.038883, 0.003841],
    [0.122338, 0.026921, 0.034119, 0.005598],
    [0.019298, 0.039353, 0.033461, 0.007696],
    [0.034516, 0.011042, 0.017631, 0.006592],
    [0.110704, 0.007882, 0.084094, 0.013936],
    [0.151145, 0.007792, 0.071911, 0.001953],
    [0.094230, 0.171092, 0.129790, 0.034389],
    [0.055577, 0.004764, 0.023422, 0.001907],
    [0.102049, 0.088707, 0.071913, 0.041321],
    [0.104891, 0.085348, 0.073928, 0.046732],
    [0.048899, 0.003160, 0.035818, 0.016929],
    [0.051347, 0.089417, 0.062682, 0.021600],
];
