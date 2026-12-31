//! The parameters: Noteahead's knobs, a switch for the legato, and a level in dB. Each is stored as an int, which its
//! [`Law`] gives a value and a text.

use lemon_small_fx::Setting;
use lemon_small_fx::params::{leading_number, nearest_rising};

use crate::engine::Settings;
use crate::string::StringSettings;

/// The steps of a fine knob.
const FINE: i32 = 1000;

/// What a setting's int means.
#[derive(Clone, Copy, Debug)]
pub enum Law {
    /// One of these.
    Names(&'static [&'static str]),
    /// Hundredths.
    Percent,
    /// A share in [`FINE`] steps.
    Fine,
    /// Steps of `step`.
    Steps {
        step: f64,
        decimals: usize,
        unit: &'static str,
    },
    /// [`FINE`] equal ratios from `min` to `max`; `off`: at this end it does nothing.
    Ratio {
        min: f64,
        max: f64,
        decimals: usize,
        unit: &'static str,
        off: Option<i32>,
    },
}

impl Law {
    /// The setting's value.
    pub fn value(self, v: i32) -> f64 {
        let v = f64::from(v);
        match self {
            Self::Names(_) => v,
            Self::Percent => v / 100.0,
            Self::Fine => v / f64::from(FINE),
            Self::Steps { step, .. } => v * step,
            Self::Ratio { min, max, .. } => min * (max / min).powf(v / f64::from(FINE)),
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
            Self::Fine => format!("{:.1}%", self.value(v) * 100.0),
            // The filter lets everything through a step before its end too.
            Self::Ratio { off: Some(off), .. } if v.abs_diff(off) <= 1 => "Off".into(),
            Self::Ratio { off: Some(_), .. } if self.value(v) < 100.0 => {
                format!("{:.1} Hz", self.value(v))
            }
            Self::Steps { decimals, unit, .. } | Self::Ratio { decimals, unit, .. } => {
                format!("{:.decimals$} {unit}", self.value(v))
            }
        }
    }

    /// A typed value as the nearest int of `range`; a name by its first letters.
    pub fn parse(self, range: (i32, i32), text: &str) -> Option<i32> {
        let text = text.trim().to_lowercase();
        match self {
            Self::Names(names) => {
                let found = |n: &&str| n.to_lowercase().starts_with(&text);
                let i = names.iter().position(found).filter(|_| !text.is_empty());
                return i32::try_from(i?).ok();
            }
            Self::Ratio { off: Some(v), .. } if text == "off" => return Some(v),
            _ => {}
        }
        let mut number = leading_number(&text)?;
        if matches!(self, Self::Percent | Self::Fine) {
            number /= 100.0;
        }
        Some(nearest_rising(range, number, |v| self.value(v)))
    }
}

const fn ratio(min: f64, max: f64, decimals: usize, unit: &'static str) -> Law {
    Law::Ratio {
        min,
        max,
        decimals,
        unit,
        off: None,
    }
}

const fn cut(off: i32) -> Law {
    Law::Ratio {
        min: 20.0,
        max: 20_000.0,
        decimals: 0,
        unit: "Hz",
        off: Some(off),
    }
}

/// What a note does that overlaps one within the hand's reach.
pub const OVERLAPS: [&str; 2] = ["Pluck", "Legato"];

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
    Position "position" "Pluck position" 0..=1000, 545, None, ratio(40.0, 300.0, 0, "mm");
    Finger "finger" "Finger hardness" 0..=1000, 396, None, Law::Fine;
    Velocity "velocity" "Velocity sensitivity" 0..=100, 70, None, Law::Percent;
    Legato "legato" "Overlapping notes" 0..=1, 1, None, Law::Names(&OVERLAPS);
    Neck "neck" "Neck pickup" 0..=100, 100, None, Law::Percent;
    Bridge "bridge" "Bridge pickup" 0..=100, 100, None, Law::Percent;
    Tone "tone" "Tone" 0..=100, 90, None, Law::Percent;
    Sustain "sustain" "Sustain" 0..=1000, 815, None, ratio(2.0, 40.0, 1, "s");
    Brightness "brightness" "Brightness" 0..=1000, 678, None, Law::Fine;
    Release "release" "Release" 0..=1000, 458, None, ratio(20.0, 1000.0, 0, "ms");
    LowCut "lowCut" "Low cut" 0..=1000, 0, None, cut(0);
    HighCut "highCut" "High cut" 0..=1000, 1000, None, cut(1000);
    BendRange "bendRange" "Pitch bend range" 0..=24, 2, None, Law::Steps { step: 1.0, decimals: 0, unit: "st" };
    Volume "volume" "Volume" -300..=120, 0, Some(0), Law::Steps { step: 0.1, decimals: 1, unit: "dB" };
}

pub fn text(k: usize, v: i32) -> String {
    LAWS[k].text(v)
}

pub fn parse(k: usize, text: &str) -> Option<i32> {
    LAWS[k].parse(SETTINGS[k].range, text)
}

/// The settings as ints, in the order of [`P`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Values(pub [i32; COUNT]);

impl Values {
    pub fn get(&self, p: P) -> f64 {
        LAWS[p as usize].value(self.0[p as usize])
    }

    /// What they give the engine.
    pub fn settings(&self) -> Settings {
        // From soft and dull to hard and bright, by equal ratios.
        let falling = |p: P, from: f64, to: f64| from * (to / from).powf(self.get(p));
        let place = |p: P| f64::from(self.0[p as usize]) / f64::from(FINE);
        Settings {
            string: StringSettings {
                pluck_mm: self.get(P::Position),
                finger_mm: falling(P::Finger, 25.0, 3.0),
                sustain_s: self.get(P::Sustain),
                loss_per_hz: falling(P::Brightness, 0.010, 0.001),
                release_s: self.get(P::Release) / 1000.0,
                neck: self.get(P::Neck),
                bridge: self.get(P::Bridge),
            },
            tone: self.get(P::Tone),
            velocity: self.get(P::Velocity) as f32,
            legato: self.0[P::Legato as usize] != 0,
            low_cut: place(P::LowCut),
            high_cut: place(P::HighCut),
            bend_range: self.get(P::BendRange),
            gain: 10f64.powf(self.get(P::Volume) / 20.0),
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
        assert_eq!(parse(P::Legato as usize, "leg"), Some(1));
        assert_eq!(parse(P::HighCut as usize, "off"), Some(1000));
        assert_eq!(parse(P::Tone as usize, "loud"), None);
    }

    /// A new instance sounds as Noteahead's.
    #[test]
    fn the_starts_are_the_originals() {
        let got = Values(std::array::from_fn(|k| SETTINGS[k].start)).settings();
        let want = Settings::default();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.005 * b, "{a} {b}");
        near(got.string.pluck_mm, want.string.pluck_mm);
        near(got.string.finger_mm, want.string.finger_mm);
        near(got.string.sustain_s, want.string.sustain_s);
        near(got.string.loss_per_hz, want.string.loss_per_hz);
        near(got.string.release_s, want.string.release_s);
        let same = Settings {
            string: want.string,
            ..got
        };
        assert_eq!(same, want);
    }
}
