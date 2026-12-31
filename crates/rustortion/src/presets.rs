//! Rustortion's presets as settings of the port (`presets/*.json`), but for its echoes and reverbs, which are the
//! rack's here, and those that only shift another one's pitch. Where one plays through a cabinet that is not here, it
//! has the one of ours that sounds nearest. High Gain's first four triodes, each a little different, are one, four
//! times. `Volume` evens out their levels.

use std::fmt::Write;

use crate::settings::{LAWS, P, SETTINGS, Values};

pub struct Preset {
    pub name: &'static str,
    /// What differs from a new instance, as values of the settings.
    changes: &'static [(P, f64)],
}

const fn preset(name: &'static str, changes: &'static [(P, f64)]) -> Preset {
    Preset { name, changes }
}

impl Preset {
    /// Every setting.
    pub fn values(&self) -> Values {
        let mut v = Values::starts();
        for &(p, value) in self.changes {
            let k = p as usize;
            v.0[k] = LAWS[k].nearest(SETTINGS[k].range, value);
        }
        v
    }

    /// The plugin state that has them, as nih-plug saves it (JSON).
    pub fn state(&self) -> Vec<u8> {
        let mut json = format!(r#"{{"version":"{}","params":{{"#, env!("CARGO_PKG_VERSION"));
        for (k, (s, v)) in SETTINGS.iter().zip(self.values().0).enumerate() {
            let comma = if k == 0 { "" } else { "," };
            let _ = write!(json, r#"{comma}"{}":{{"i32":{v}}}"#, s.id);
        }
        json.push_str(r#"},"fields":{}}"#);
        json.into_bytes()
    }
}

/// Clippers, orders and the like by their place in the lists.
#[rustfmt::skip]
pub const PRESETS: &[Preset] = &[
    preset("Bitey", &[
        (P::LowCut, 187.0), (P::HighCut, 7469.0), (P::OrderOf, 1.0),
        (P::Pre1Type, 5.0), (P::Pre1Gain, 6.5),
        (P::ToneModel, 2.0), (P::Mid, 1.25), (P::Treble, 1.35), (P::Presence, 1.2),
        (P::GateThreshold, -20.0), (P::GateHold, 10.0), (P::GateRelease, 100.0),
        (P::CompThreshold, -16.0), (P::CompRatio, 4.0), (P::CompMakeup, 18.5), (P::CompRelease, 80.0),
        (P::Pre2Type, 5.0), (P::Pre2Gain, 5.0), (P::PowerClass, 0.0), (P::Cabinet, 8.0), (P::Volume, -12.9),
    ]),
    preset("Clean", &[
        (P::LowCut, 117.0), (P::HighCut, 7174.0),
        (P::CompThreshold, -20.0), (P::CompRatio, 4.0), (P::CompMakeup, 3.9),
        (P::Pre1Gain, 1.1), (P::Bass, 1.05), (P::Mid, 1.4), (P::Treble, 1.25), (P::Presence, 1.45),
        (P::PowerClass, 0.0),
        (P::SatOn, 1.0), (P::SatLow, 0.10), (P::SatMid, 0.18), (P::SatHigh, 0.11), (P::SatMidLevel, 1.54),
        (P::SatLowSplit, 325.0), (P::SatHighSplit, 2850.0),
        (P::Eq0, -8.6), (P::Eq1, -7.0), (P::Eq2, -3.3), (P::Eq7, 2.8), (P::Eq8, 3.6), (P::Eq9, 1.6), (P::Eq10, 3.1),
        (P::Eq11, 3.2), (P::Eq12, -0.3), (P::Eq13, -4.9), (P::Eq14, -3.0), (P::Eq15, -4.3),
        (P::Cabinet, 10.0), (P::Volume, 5.5),
    ]),
    preset("Clean Overdrive", &[
        (P::LowCut, 197.0), (P::HighCut, 7625.0),
        (P::CompThreshold, -20.0), (P::CompRatio, 4.0), (P::CompMakeup, 3.9),
        (P::Pre1Type, 5.0), (P::Pre1Gain, 1.1), (P::Bass, 1.05), (P::Mid, 1.35), (P::Treble, 1.2), (P::Presence, 1.55),
        (P::Pre2Type, 1.0), (P::Pre2Gain, 1.2), (P::PowerDrive, 0.95), (P::Volume, -8.7),
    ]),
    preset("Crunch", &[
        (P::LowCut, 150.0), (P::HighCut, 20_000.0),
        (P::CompThreshold, -20.0), (P::CompRatio, 4.0), (P::CompMakeup, 8.0),
        (P::Pre1Type, 2.0), (P::Pre1Gain, 6.0), (P::Bass, 0.65), (P::Mid, 0.7), (P::Treble, 0.6), (P::Presence, 0.7),
        (P::PowerClass, 0.0), (P::Volume, -3.4),
    ]),
    preset("Djent", &[
        (P::LowCut, 133.0), (P::HighCut, 7469.0), (P::OrderOf, 1.0),
        (P::Pre1Type, 5.0), (P::Pre1Gain, 2.3),
        (P::ToneModel, 0.0), (P::Bass, 0.9), (P::Mid, 1.2), (P::Treble, 1.1), (P::Presence, 0.95),
        (P::GateThreshold, -20.0), (P::GateHold, 10.0), (P::GateRelease, 100.0),
        (P::CompThreshold, -14.0), (P::CompRatio, 4.0), (P::CompMakeup, 18.5), (P::CompRelease, 80.0),
        (P::Pre2Type, 5.0), (P::Pre2Gain, 6.5), (P::Pre2Bias, 0.7), (P::PowerClass, 0.0),
        (P::SatOn, 1.0), (P::SatLow, 0.42), (P::SatMid, 0.6), (P::SatHigh, 0.64),
        (P::SatLowLevel, 0.92), (P::SatMidLevel, 0.98), (P::SatHighLevel, 0.98),
        (P::SatLowSplit, 413.0), (P::SatHighSplit, 2410.0),
        (P::Eq0, -9.2), (P::Eq1, -8.6), (P::Eq2, -5.7), (P::Eq3, -3.5), (P::Eq4, -0.3), (P::Eq12, -0.3), (P::Eq13, -0.4),
        (P::Eq14, -2.0), (P::Eq15, -6.7),
        (P::Cabinet, 9.0), (P::Volume, -18.3),
    ]),
    preset("Funky Bass", &[
        (P::LowCut, 25.0), (P::HighCut, 7341.0),
        (P::CompThreshold, -20.0), (P::CompRatio, 4.0), (P::CompMakeup, 3.9),
        (P::Pre1Type, 0.0), (P::Bass, 0.9), (P::Mid, 0.95), (P::Treble, 0.85), (P::Presence, 0.85),
        (P::PowerDrive, 0.95), (P::Cabinet, 12.0), (P::Volume, -2.7),
    ]),
    preset("High Gain", &[
        (P::LowCut, 80.0), (P::HighCut, 9000.0), (P::OrderOf, 2.0),
        (P::GateThreshold, -40.0), (P::GateHold, 80.0), (P::GateRelease, 150.0),
        (P::Pre1Gain, 4.48), (P::Pre1Bias, 0.12), (P::Pre1Stages, 4.0),
        (P::Pre2Type, 6.0), (P::Pre2Gain, 5.8), (P::Pre2Bias, -0.05),
        (P::ToneModel, 2.0), (P::Bass, 0.9), (P::Presence, 0.65), (P::PowerDrive, 0.15),
        (P::SatOn, 1.0), (P::SatLow, 0.06), (P::SatMid, 0.16), (P::SatHigh, 0.10),
        (P::SatLowLevel, 0.73), (P::SatMidLevel, 0.87), (P::SatHighLevel, 0.84),
        (P::SatLowSplit, 347.0), (P::SatHighSplit, 2810.0),
        (P::Eq0, -7.8), (P::Eq1, -5.9), (P::Eq2, -3.2), (P::Eq3, -3.5), (P::Eq4, -2.0), (P::Eq5, -1.1), (P::Eq6, -0.1),
        (P::Eq7, 0.5), (P::Eq9, -1.6), (P::Eq11, -0.8), (P::Eq13, -1.6), (P::Eq14, -2.7), (P::Eq15, -3.5),
        (P::Cabinet, 11.0), (P::Volume, -3.1),
    ]),
    preset("Petrucci", &[
        (P::LowCut, 187.0), (P::HighCut, 7469.0), (P::OrderOf, 1.0),
        (P::Pre1Type, 5.0), (P::Pre1Gain, 2.3),
        (P::ToneModel, 2.0), (P::Mid, 1.25), (P::Treble, 1.35), (P::Presence, 0.95),
        (P::GateThreshold, -20.0), (P::GateHold, 10.0), (P::GateRelease, 100.0),
        (P::CompThreshold, -14.0), (P::CompRatio, 4.0), (P::CompMakeup, 18.5), (P::CompRelease, 80.0),
        (P::Pre2Type, 5.0), (P::Pre2Gain, 6.0), (P::Pre2Bias, 0.7), (P::PowerClass, 0.0), (P::Cabinet, 9.0), (P::Volume, -14.9),
    ]),
    preset("Sabbath", &[
        (P::LowCut, 131.0), (P::HighCut, 3295.0), (P::OrderOf, 1.0),
        (P::Pre1Type, 5.0), (P::Pre1Gain, 5.3), (P::Bass, 0.55), (P::Mid, 0.8), (P::Treble, 0.7), (P::Presence, 0.6),
        (P::GateThreshold, -40.0), (P::GateHold, 10.0), (P::GateRelease, 100.0),
        (P::CompThreshold, -12.0), (P::CompRatio, 4.0), (P::CompMakeup, 11.4), (P::CompRelease, 80.0),
        (P::Pre2Type, 1.0), (P::Pre2Gain, 4.2), (P::PowerClass, 0.0), (P::Cabinet, 8.0), (P::Volume, -15.9),
    ]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Law;

    #[test]
    fn every_preset_names_settings_once_and_says_values_they_have() {
        for p in PRESETS {
            let v = p.values();
            for (i, &(k, want)) in p.changes.iter().enumerate() {
                assert!(p.changes[..i].iter().all(|c| c.0 != k), "{}: {k:?}", p.name);
                let got = LAWS[k as usize].value(v.0[k as usize]);
                let near = match LAWS[k as usize] {
                    Law::Ratio { .. } => 0.004 * want,
                    _ => 1e-6,
                };
                assert!((got - want).abs() <= near, "{}: {k:?} {got}", p.name);
            }
        }
    }
}
