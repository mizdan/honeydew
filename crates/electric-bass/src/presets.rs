//! Noteahead's thirteen Electric Bass presets, by Jussi Lind (`electric_bass_presets.cpp`), as settings of the port.

use std::fmt::Write;

use crate::settings::{COUNT, P, SETTINGS, Values};

pub struct Preset {
    pub name: &'static str,
    /// What differs from a new instance.
    changes: &'static [(P, i32)],
}

const fn preset(name: &'static str, changes: &'static [(P, i32)]) -> Preset {
    Preset { name, changes }
}

impl Preset {
    /// Every setting.
    pub fn values(&self) -> Values {
        let mut v: [i32; COUNT] = std::array::from_fn(|k| SETTINGS[k].start);
        for &(p, value) in self.changes {
            v[p as usize] = value;
        }
        Values(v)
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

/// `Dark Neck` and `Jazz Open` are the two recordings the model is fitted to. `Volume` evens out what the pickups and
/// the tone do to the level.
#[rustfmt::skip]
pub const PRESETS: &[Preset] = &[
    preset("Init", &[]),
    preset("Dark Neck", &[(P::Position, 625), (P::Bridge, 8), (P::Tone, 26), (P::Volume, 35)]),
    preset("Dub", &[(P::Position, 910), (P::Finger, 60), (P::Sustain, 673), (P::Brightness, 301), (P::Bridge, 0), (P::Tone, 10), (P::Volume, 60)]),
    preset("Flatwound", &[(P::Position, 846), (P::Finger, 105), (P::Sustain, 463), (P::Brightness, 155), (P::Release, 281), (P::Bridge, 0), (P::Tone, 40), (P::Volume, 52)]),
    preset("Jazz Bridge", &[(P::Position, 278), (P::Finger, 673), (P::Neck, 25), (P::Tone, 100), (P::Volume, -13)]),
    preset("Jazz Neck", &[(P::Position, 688), (P::Bridge, 0), (P::Tone, 80), (P::Volume, 22)]),
    preset("Jazz Open", &[(P::Position, 408), (P::Neck, 75), (P::Tone, 100), (P::Volume, 13)]),
    preset("Muted", &[(P::Position, 455), (P::Finger, 241), (P::Sustain, 0), (P::Brightness, 97), (P::Release, 177), (P::Tone, 60), (P::Volume, 18)]),
    preset("P-Bass", &[(P::Position, 566), (P::Bridge, 15), (P::Tone, 75), (P::Volume, 24)]),
    preset("P-Bass Flats", &[(P::Position, 585), (P::Finger, 273), (P::Sustain, 537), (P::Brightness, 222), (P::Release, 354), (P::Bridge, 15), (P::Tone, 55), (P::Volume, 39)]),
    preset("P-Bass Pick", &[(P::Position, 402), (P::Finger, 1000), (P::Brightness, 745), (P::Release, 354), (P::Bridge, 15), (P::Tone, 85), (P::Volume, -27)]),
    preset("Roundwound", &[(P::Position, 455), (P::Finger, 759), (P::Sustain, 904), (P::Brightness, 921), (P::Tone, 100), (P::Volume, -43)]),
    preset("Thumb", &[(P::Position, 799), (P::Finger, 0), (P::Bridge, 50), (P::Tone, 70), (P::Volume, 48)]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_names_settings_once_and_within_their_ranges() {
        for p in PRESETS {
            for (i, &(k, v)) in p.changes.iter().enumerate() {
                let (lo, hi) = SETTINGS[k as usize].range;
                assert!((lo..=hi).contains(&v), "{}: {k:?} {v}", p.name);
                assert!(p.changes[..i].iter().all(|c| c.0 != k), "{}: {k:?}", p.name);
            }
        }
    }
}
