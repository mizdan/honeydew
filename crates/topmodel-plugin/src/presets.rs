//! Twenty of TopModel's own presets, by mtyas (`Source/Presets/NewPresets.cpp`), as settings of the port. It has no
//! chorus, tremolo, tape wobble, echo or reverb, so theirs are left out, and what is named for one loses the name:
//! `Vibraphone` was `Vibraphone, Motor On`, `Kalimba` was `Kalimba and Tape`. No preset has more than 8 voices, the
//! synth's own start, for slow phones. Volume and Preamp level are trimmed to the levels Honeydew's other banks keep
//! (`tests/content_presets.rs`).

use std::fmt::Write;

use crate::settings::{COUNT, P, SETTINGS, Values};

pub struct Preset {
    /// Its folder in the picker.
    pub category: &'static str,
    pub name: &'static str,
    /// What differs from [`BASE`].
    changes: &'static [(P, i32)],
}

const fn preset(
    category: &'static str,
    name: &'static str,
    changes: &'static [(P, i32)],
) -> Preset {
    Preset {
        category,
        name,
        changes,
    }
}

/// What a preset that says nothing of a setting has there, where that isn't the setting's start: the original's
/// `Bank::add`.
const BASE: &[(P, i32)] = &[
    (P::Contact, 15),
    (P::Click, 25),
    (P::Grit, 20),
    (P::Density, 50),
    (P::Scatter, 357),
    (P::Decay, 642),
    (P::Brightness, 60),
    (P::Inharmonicity, 5),
    (P::Damper, 30),
    (P::Drop, 0),
    (P::DropTime, 415),
    (P::Bloom, 25),
    (P::Body, 0),
    (P::BodyResonance, 50),
    (P::BodyMix, 50),
    (P::Pickup, 2),
    (P::PickupPosition, 80),
    (P::PickupDrive, 10),
    (P::PickupTone, 65),
    (P::Preamp, 0),
    (P::PreampDrive, 10),
];

impl Preset {
    /// Every setting.
    pub fn values(&self) -> Values {
        let mut v: [i32; COUNT] = std::array::from_fn(|k| SETTINGS[k].start);
        for &(p, value) in BASE.iter().chain(self.changes) {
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

/// Listed in the picker by folder, then name.
pub const PRESETS: &[Preset] = &[
    preset(
        "Strings",
        "Bright Six String",
        &[
            (P::Exciter, 1),
            (P::Hardness, 78),
            (P::Contact, 18),
            (P::Stiffness, 60),
            (P::Strum, 38),
            (P::Decay, 674),
            (P::Brightness, 72),
            (P::Body, 1),
            (P::BodyResonance, 55),
            (P::BodyMix, 70),
            (P::Volume, 68),
        ],
    ),
    preset(
        "Strings",
        "Nylon by the Window",
        &[
            (P::Exciter, 1),
            (P::Hardness, 30),
            (P::Contact, 28),
            (P::Stiffness, 25),
            (P::Decay, 571),
            (P::Brightness, 42),
            (P::Body, 1),
            (P::BodySize, 110),
            (P::BodyMix, 75),
            (P::Volume, 60),
        ],
    ),
    preset(
        "Strings",
        "Harp on a Hill",
        &[
            (P::Exciter, 1),
            (P::Hardness, 45),
            (P::Contact, 38),
            (P::Decay, 757),
            (P::Brightness, 55),
            (P::Damper, 80),
            (P::Body, 7),
            (P::BodySize, 120),
            (P::BodyMix, 65),
            (P::Volume, 33),
        ],
    ),
    preset(
        "Strings",
        "Rattling Sitar",
        &[
            (P::Exciter, 1),
            (P::Hardness, 75),
            (P::Contact, 7),
            (P::Decay, 757),
            (P::Brightness, 80),
            (P::Object, 3),
            (P::ObjectSize, 80),
            (P::ObjectPosition, 4),
            (P::Body, 1),
            (P::BodySize, 130),
            (P::BodyMix, 50),
            (P::Preamp, 3),
            (P::PreampDrive, 30),
            (P::Volume, 65),
        ],
    ),
    preset(
        "Strings",
        "Diode Harpsichord",
        &[
            (P::Exciter, 1),
            (P::Hardness, 92),
            (P::Contact, 8),
            (P::Stiffness, 85),
            (P::Decay, 587),
            (P::Brightness, 82),
            (P::Damper, 10),
            (P::Body, 2),
            (P::BodyMix, 40),
            (P::Preamp, 4),
            (P::PreampDrive, 45),
            (P::PreampTone, 50),
            (P::Volume, 44),
        ],
    ),
    preset(
        "Strings",
        "Solo Cello",
        &[
            (P::Exciter, 2),
            (P::BowSpeed, 55),
            (P::BowForce, 60),
            (P::Grit, 30),
            (P::Contact, 12),
            (P::Decay, 531),
            (P::Brightness, 55),
            (P::Damper, 20),
            (P::Body, 3),
            (P::BodySize, 160),
            (P::BodyMix, 75),
            (P::Voices, 2),
            (P::Volume, 66),
        ],
    ),
    preset(
        "Strings",
        "Upright in the Corner",
        &[
            (P::Exciter, 1),
            (P::Hardness, 42),
            (P::Contact, 22),
            (P::Stiffness, 30),
            (P::Decay, 539),
            (P::Brightness, 38),
            (P::Damper, 18),
            (P::Body, 3),
            (P::BodySize, 190),
            (P::BodyResonance, 60),
            (P::BodyMix, 70),
            (P::Preamp, 3),
            (P::PreampDrive, 25),
            (P::Voices, 4),
            (P::Volume, 46),
        ],
    ),
    preset(
        "Strings",
        "Iron Core Bass",
        &[
            (P::Exciter, 1),
            (P::Hardness, 66),
            (P::Contact, 12),
            (P::Decay, 674),
            (P::Brightness, 55),
            (P::Pickup, 0),
            (P::PickupPosition, 78),
            (P::PickupDrive, 25),
            (P::Preamp, 3),
            (P::PreampDrive, 62),
            (P::PreampTone, 50),
            (P::Voices, 4),
            (P::Volume, 38),
        ],
    ),
    preset(
        "Bars",
        "Marimba with Hard Sticks",
        &[
            (P::Hardness, 95),
            (P::Click, 50),
            (P::Shape, 2),
            (P::Contact, 42),
            (P::Decay, 392),
            (P::Brightness, 65),
            (P::Material, 30),
            (P::Body, 8),
            (P::BodyMix, 60),
            (P::PreampLevel, 147),
            (P::Volume, 50),
        ],
    ),
    preset(
        "Bars",
        "Rosewood Rolls",
        &[
            (P::Hardness, 38),
            (P::Shape, 2),
            (P::Contact, 45),
            (P::Roll, 115),
            (P::Decay, 418),
            (P::Brightness, 45),
            (P::Material, 30),
            (P::Body, 8),
            (P::BodyMix, 70),
            (P::Volume, 64),
        ],
    ),
    preset(
        "Bars",
        "Vibraphone",
        &[
            (P::Hardness, 48),
            (P::Shape, 2),
            (P::Contact, 40),
            (P::Decay, 805),
            (P::Brightness, 50),
            (P::Damper, 40),
            (P::Material, 85),
            (P::Body, 8),
            (P::BodyMix, 55),
            (P::PreampLevel, 149),
            (P::Volume, 45),
        ],
    ),
    preset(
        "Bars",
        "Bowed Vibraphone",
        &[
            (P::Exciter, 2),
            (P::BowSpeed, 40),
            (P::BowForce, 45),
            (P::Grit, 10),
            (P::Shape, 2),
            (P::Contact, 5),
            (P::Decay, 805),
            (P::Brightness, 45),
            (P::Damper, 75),
            (P::Material, 80),
            (P::Body, 8),
            (P::BodyMix, 50),
            (P::PreampLevel, 181),
            (P::Volume, 150),
        ],
    ),
    preset(
        "Bars",
        "Kalimba",
        &[
            (P::Exciter, 1),
            (P::Hardness, 55),
            (P::Shape, 1),
            (P::Contact, 60),
            (P::Decay, 484),
            (P::Brightness, 50),
            (P::Body, 8),
            (P::BodyMix, 55),
            (P::Preamp, 2),
            (P::PreampDrive, 30),
            (P::Volume, 44),
        ],
    ),
    preset(
        "Bars",
        "Pan on the Beach",
        &[
            (P::Hardness, 55),
            (P::Shape, 6),
            (P::Contact, 35),
            (P::Decay, 556),
            (P::Brightness, 60),
            (P::Damper, 40),
            (P::Body, 9),
            (P::BodyMix, 55),
            (P::PreampLevel, 189),
            (P::Volume, 75),
        ],
    ),
    preset(
        "Bars",
        "Gamelan at Dusk",
        &[
            (P::Hardness, 62),
            (P::Shape, 2),
            (P::MorphTo, 4),
            (P::Morph, 35),
            (P::Contact, 30),
            (P::Decay, 703),
            (P::Brightness, 60),
            (P::Bloom, 90),
            (P::Damper, 50),
            (P::Material, 75),
            (P::Body, 9),
            (P::BodyMix, 40),
            (P::PreampLevel, 183),
            (P::Volume, 50),
        ],
    ),
    preset(
        "Drums",
        "Low Tom Skin",
        &[
            (P::Hardness, 45),
            (P::Shape, 3),
            (P::Contact, 30),
            (P::Decay, 442),
            (P::Brightness, 45),
            (P::Drop, 40),
            (P::DropTime, 494),
            (P::Body, 5),
            (P::BodySize, 140),
            (P::BodyMix, 70),
            (P::Preamp, 3),
            (P::PreampDrive, 40),
            (P::PreampLevel, 121),
            (P::Volume, 110),
        ],
    ),
    preset(
        "Drums",
        "Kick through Iron",
        &[
            (P::Hardness, 90),
            (P::Click, 60),
            (P::Shape, 3),
            (P::Contact, 45),
            (P::Decay, 312),
            (P::Brightness, 40),
            (P::Damper, 80),
            (P::Drop, 110),
            (P::DropTime, 354),
            (P::Body, 5),
            (P::BodySize, 170),
            (P::BodyMix, 65),
            (P::Preamp, 3),
            (P::PreampDrive, 70),
            (P::Voices, 2),
            (P::PreampLevel, 118),
            (P::Volume, 110),
        ],
    ),
    preset(
        "Drums",
        "Hand Drum",
        &[
            (P::Hardness, 35),
            (P::Click, 40),
            (P::Shape, 3),
            (P::Contact, 18),
            (P::Decay, 347),
            (P::Brightness, 60),
            (P::Drop, 15),
            (P::DropTime, 444),
            (P::Body, 5),
            (P::BodySize, 90),
            (P::BodyMix, 60),
            (P::PreampLevel, 200),
            (P::Volume, 105),
        ],
    ),
    preset(
        "Drums",
        "Timpani Roll",
        &[
            (P::Hardness, 22),
            (P::Shape, 3),
            (P::Contact, 22),
            (P::Roll, 140),
            (P::Decay, 608),
            (P::Brightness, 35),
            (P::Damper, 60),
            (P::Drop, 4),
            (P::Body, 5),
            (P::BodySize, 200),
            (P::BodyMix, 60),
            (P::PreampLevel, 143),
            (P::Volume, 110),
        ],
    ),
    preset(
        "Drums",
        "Brushes",
        &[
            (P::Exciter, 3),
            (P::Hardness, 70),
            (P::Density, 75),
            (P::Scatter, 629),
            (P::Shape, 3),
            (P::Decay, 269),
            (P::Brightness, 75),
            (P::Body, 5),
            (P::BodySize, 80),
            (P::BodyMix, 55),
            (P::PreampLevel, 200),
            (P::Volume, 150),
        ],
    ),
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
            assert!(p.values().get(P::Voices) <= 8.0, "{}", p.name);
        }
    }
}
