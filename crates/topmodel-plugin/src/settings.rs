//! The parameters: TopModel's own, by their ids there, so that its presets can be carried over. Each is stored as an
//! int, which its [`Law`] gives a value and a text.

use honeydew_topmodel::{
    Body, Exciter, Extras, MAX_VOICES, NoteSettings, Object, Pickup, Preamp, Shape,
};
use lemon_small_fx::Setting;
use lemon_small_fx::params::{leading_number, nearest_rising};

/// What a setting's int means.
#[derive(Clone, Copy, Debug)]
pub enum Law {
    /// One of these.
    Names(&'static [&'static str]),
    /// Hundredths.
    Percent,
    /// Steps of `step`; `off`: 0 is "Off".
    Steps {
        step: f32,
        decimals: usize,
        unit: &'static str,
        off: bool,
    },
    /// 0..=[`CURVE`] over `min..=max`, finer near `min` the smaller `skew` is (JUCE's law for its knobs).
    Curve {
        min: f32,
        max: f32,
        skew: f32,
        decimals: usize,
        unit: &'static str,
    },
}

/// The steps of a [`Law::Curve`].
const CURVE: i32 = 1000;

impl Law {
    /// The setting's value.
    pub fn value(self, v: i32) -> f32 {
        match self {
            Self::Names(_) => v as f32,
            Self::Percent => v as f32 / 100.0,
            Self::Steps { step, .. } => v as f32 * step,
            Self::Curve { min, max, skew, .. } => {
                min + (max - min) * (v as f32 / CURVE as f32).powf(1.0 / skew)
            }
        }
    }

    pub fn text(self, v: i32) -> String {
        match self {
            Self::Names(names) => (usize::try_from(v).ok())
                .and_then(|i| names.get(i))
                .copied()
                .unwrap_or_default()
                .into(),
            Self::Percent => format!("{v}%"),
            Self::Steps { off: true, .. } if v == 0 => "Off".into(),
            Self::Steps { decimals, unit, .. } | Self::Curve { decimals, unit, .. } => {
                let text = format!("{:.decimals$} {unit}", self.value(v));
                text.trim_end().into()
            }
        }
    }

    /// A typed value as the nearest int of `range`; a name by its first letters.
    pub fn parse(self, range: (i32, i32), text: &str) -> Option<i32> {
        let text = text.trim().to_lowercase();
        if let Self::Names(names) = self {
            let at = |found: fn(&str, &str) -> bool| {
                names.iter().position(|n| found(&n.to_lowercase(), &text))
            };
            let whole = at(|name, text| name == text);
            let i =
                whole.or_else(|| at(|name, text| !text.is_empty() && name.starts_with(text)))?;
            return i32::try_from(i).ok();
        }
        if text == "off" {
            return Some(range.0);
        }
        let mut number = leading_number(&text)?;
        if matches!(self, Self::Percent) {
            number /= 100.0;
        }
        Some(nearest_rising(range, number, |v| f64::from(self.value(v))))
    }
}

const fn steps(step: f32, decimals: usize, unit: &'static str, off: bool) -> Law {
    Law::Steps {
        step,
        decimals,
        unit,
        off,
    }
}

const fn curve(min: f32, max: f32, skew: f32, decimals: usize, unit: &'static str) -> Law {
    Law::Curve {
        min,
        max,
        skew,
        decimals,
        unit,
    }
}

pub const EXCITERS: [&str; 4] = ["Strike", "Pluck", "Bow", "Noise"];
pub const SHAPES: [&str; 7] = [
    "String",
    "Tine",
    "Bar",
    "Membrane",
    "Plate",
    "Reed",
    "Steel pan",
];
pub const PICKUPS: [&str; 5] = [
    "Magnetic",
    "Piezo",
    "Microphone",
    "Electrostatic",
    "Dual coil",
];
pub const BODIES: [&str; 10] = [
    "Off",
    "Guitar",
    "Soundboard",
    "Violin",
    "Tonebar",
    "Drum shell",
    "Reed bar",
    "Harp",
    "Marimba",
    "Steel drum",
];
pub const PREAMPS: [&str; 7] = [
    "Clean",
    "Tube",
    "Tape",
    "Transformer",
    "Diodes",
    "Germanium",
    "Console",
];
const OBJECTS: [&str; 5] = ["Nothing", "Rubber", "Bolt", "Screw", "Paper"];

/// The table below as the index of each setting ([`P`]), what the editor and hosts read ([`SETTINGS`]) and the laws.
macro_rules! settings {
    ($($p:ident $id:literal $name:literal $lo:literal..=$hi:literal, $start:literal, $magnet:expr, $law:expr;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum P {
            $($p),+
        }

        pub const COUNT: usize = [$(P::$p),+].len();

        pub static SETTINGS: [Setting; COUNT] = [
            $(Setting { id: $id, name: $name, range: ($lo, $hi), start: $start, magnet: $magnet }),+
        ];

        pub const LAWS: [Law; COUNT] = [$($law),+];
    };
}

// New ones go last: a saved song names them by id, automation in the rack by place.
settings! {
    Exciter "exciterType" "Exciter" 0..=3, 0, None, Law::Names(&EXCITERS);
    Hardness "hardness" "Hardness" 0..=100, 50, None, Law::Percent;
    Contact "contactPos" "Contact position" 2..=98, 20, None, Law::Percent;
    Stiffness "stiffness" "Exciter stiffness" 5..=95, 50, None, Law::Percent;
    Click "strikeClick" "Click" 0..=100, 35, None, Law::Percent;
    BowSpeed "bowSpeed" "Bow speed" 5..=200, 50, None, Law::Percent;
    BowForce "bowForce" "Bow force" 5..=200, 50, None, Law::Percent;
    Grit "rosinGrit" "Rosin grit" 0..=100, 35, None, Law::Percent;
    Density "particleDensity" "Grain density" 2..=100, 60, None, Law::Percent;
    Scatter "particleScatter" "Grain scatter" 0..=1000, 401, None, curve(1.0, 150.0, 0.5, 1, "ms");
    Shape "resonatorType" "Resonator" 0..=6, 0, None, Law::Names(&SHAPES);
    Decay "decayTime" "Decay" 0..=1000, 572, None, curve(0.05, 12.0, 0.4, 2, "s");
    Brightness "brightness" "Brightness" 0..=100, 65, None, Law::Percent;
    Inharmonicity "inharmonicity" "Inharmonicity" 0..=100, 10, None, Law::Percent;
    Material "materialBalance" "Material" 0..=100, 50, None, Law::Percent;
    Bloom "beatingBloom" "Bloom" 0..=100, 30, None, Law::Percent;
    Damper "damperRelease" "Damper" 5..=100, 35, None, Law::Percent;
    Drop "pitchDropAmount" "Pitch drop" 0..=240, 70, None, steps(0.1, 1, "st", false);
    DropTime "pitchDropDecay" "Pitch drop time" 0..=1000, 415, None, curve(5.0, 500.0, 0.4, 0, "ms");
    Body "bodyType" "Body" 0..=9, 1, None, Law::Names(&BODIES);
    BodySize "bodySize" "Body size" 50..=200, 100, Some(100), Law::Percent;
    BodyResonance "bodyResonance" "Body resonance" 10..=100, 60, None, Law::Percent;
    BodyMix "bodyMix" "Body mix" 0..=100, 70, None, Law::Percent;
    Pickup "pickupType" "Pickup" 0..=4, 0, None, Law::Names(&PICKUPS);
    PickupPosition "pickupPos" "Pickup position" 2..=98, 85, None, Law::Percent;
    PickupDrive "pickupDrive" "Pickup drive" 0..=100, 30, None, Law::Percent;
    PickupTone "pickupTone" "Pickup tone" 0..=100, 60, None, Law::Percent;
    Preamp "preampMode" "Preamp" 0..=6, 1, None, Law::Names(&PREAMPS);
    PreampDrive "preampDrive" "Preamp drive" 0..=100, 15, None, Law::Percent;
    PreampTone "preampTone" "Preamp tone" 0..=100, 60, None, Law::Percent;
    PreampLevel "preampLevel" "Preamp level" 0..=200, 100, Some(100), Law::Percent;
    MorphTo "morphTo" "Morph to" 0..=6, 4, None, Law::Names(&SHAPES);
    Morph "morph" "Morph" 0..=100, 0, None, Law::Percent;
    Object "prepObject" "Prepared with" 0..=4, 0, None, Law::Names(&OBJECTS);
    ObjectSize "prepAmount" "Object size" 0..=100, 50, None, Law::Percent;
    ObjectPosition "prepPos" "Object position" 2..=50, 14, None, Law::Percent;
    Voices "polyphony" "Voices" 1..=16, 8, None, steps(1.0, 0, "", false);
    Volume "masterGain" "Volume" 0..=150, 85, None, Law::Percent;
    Roll "rollRate" "Roll" 0..=240, 0, None, steps(0.1, 1, "Hz", true);
    Strum "strumTime" "Strum" 0..=150, 0, None, steps(1.0, 0, "ms", true);
    BendRange "bendRange" "Pitch bend range" 1..=24, 2, None, steps(1.0, 0, "st", false);
    Aftertouch "aftertouch" "Aftertouch" 0..=100, 0, None, Law::Percent;
}

const _: () = assert!(MAX_VOICES == 16);

pub fn text(k: usize, v: i32) -> String {
    LAWS[k].text(v)
}

pub fn parse(k: usize, text: &str) -> Option<i32> {
    LAWS[k].parse(SETTINGS[k].range, text)
}

/// The settings as the sound plays them: ints, in the order of [`P`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Values(pub [i32; COUNT]);

impl Values {
    pub fn get(&self, p: P) -> f32 {
        LAWS[p as usize].value(self.0[p as usize])
    }

    fn pick<T: Copy>(&self, p: P, of: &[T]) -> T {
        of[usize::try_from(self.0[p as usize]).map_or(0, |i| i.min(of.len() - 1))]
    }

    pub fn body(&self) -> Body {
        self.pick(
            P::Body,
            &[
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
            ],
        )
    }

    pub fn preamp(&self) -> Preamp {
        self.pick(
            P::Preamp,
            &[
                Preamp::Clean,
                Preamp::Tube,
                Preamp::Tape,
                Preamp::Transformer,
                Preamp::Diodes,
                Preamp::Germanium,
                Preamp::Console,
            ],
        )
    }

    fn shape(&self, p: P) -> Shape {
        self.pick(
            p,
            &[
                Shape::String,
                Shape::Tine,
                Shape::Bar,
                Shape::Membrane,
                Shape::Plate,
                Shape::Reed,
                Shape::SteelPan,
            ],
        )
    }

    /// What a note struck now sounds like.
    pub fn note(&self) -> NoteSettings {
        NoteSettings {
            exciter: self.pick(
                P::Exciter,
                &[
                    Exciter::Strike,
                    Exciter::Pluck,
                    Exciter::Bow,
                    Exciter::Noise,
                ],
            ),
            hardness: self.get(P::Hardness),
            contact: self.get(P::Contact),
            stiffness: self.get(P::Stiffness),
            bow_speed: self.get(P::BowSpeed),
            bow_force: self.get(P::BowForce),
            click: self.get(P::Click),
            grit: self.get(P::Grit),
            density: self.get(P::Density),
            scatter_ms: self.get(P::Scatter),
            shape: self.shape(P::Shape),
            decay: self.get(P::Decay),
            brightness: self.get(P::Brightness),
            inharmonicity: self.get(P::Inharmonicity),
            pickup_position: self.get(P::PickupPosition),
            pitch_drop: self.get(P::Drop),
            pitch_drop_ms: self.get(P::DropTime),
            bloom: self.get(P::Bloom),
            material: self.get(P::Material),
            pickup: self.pick(
                P::Pickup,
                &[
                    Pickup::Magnetic,
                    Pickup::Piezo,
                    Pickup::Microphone,
                    Pickup::Electrostatic,
                    Pickup::DualCoil,
                ],
            ),
            pickup_drive: self.get(P::PickupDrive),
            pickup_tone: self.get(P::PickupTone),
            extras: Extras {
                morph_to: self.shape(P::MorphTo),
                morph: self.get(P::Morph),
                object: self.pick(
                    P::Object,
                    &[
                        Object::None,
                        Object::Rubber,
                        Object::Bolt,
                        Object::Screw,
                        Object::Paper,
                    ],
                ),
                amount: self.get(P::ObjectSize),
                position: self.get(P::ObjectPosition),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_typed_back_gives_the_same_text() {
        for (k, s) in SETTINGS.iter().enumerate() {
            assert!((s.range.0..=s.range.1).contains(&s.start), "{}", s.id);
            for v in s.range.0..=s.range.1 {
                let shown = text(k, v);
                let back = parse(k, &shown).unwrap_or_else(|| panic!("{} {v}: {shown}", s.id));
                assert_eq!(text(k, back), shown, "{} {v}", s.id);
            }
        }
        assert_eq!(parse(P::Body as usize, "steel"), Some(9));
        assert_eq!(parse(P::Hardness as usize, "35"), Some(35));
        assert_eq!(parse(P::Hardness as usize, "loud"), None);
    }

    /// A new instance sounds as the original's.
    #[test]
    fn the_starts_are_the_originals() {
        let v = Values(std::array::from_fn(|k| SETTINGS[k].start));
        let (got, want) = (v.note(), NoteSettings::default());
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.005 * b, "{a} {b}");
        near(got.decay, want.decay);
        near(got.scatter_ms, want.scatter_ms);
        near(got.pitch_drop_ms, want.pitch_drop_ms);
        let same = NoteSettings {
            decay: want.decay,
            scatter_ms: want.scatter_ms,
            pitch_drop_ms: want.pitch_drop_ms,
            ..got
        };
        assert_eq!(same, want);
        assert_eq!((v.body(), v.preamp()), (Body::Guitar, Preamp::Tube));
    }
}
