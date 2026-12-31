//! The parameters. Each is stored as an int, which its [`Law`] gives a value and a text.

use lemon_small_fx::Setting;
use lemon_small_fx::params::{leading_number, nearest_rising};

use crate::cab;
use crate::engine::{CASCADE, Order, PreampSettings, Settings};
use crate::stages::{BANDS, Class, Clipper, Model};

/// The steps of a knob that goes by ratios.
const FINE: i32 = 1000;

/// What a setting's int means.
#[derive(Clone, Copy, Debug)]
pub enum Law {
    /// One of these.
    Names(&'static [&'static str]),
    /// Hundredths.
    Percent,
    /// Steps of `step`; `off`: at this int it does nothing.
    Steps {
        step: f64,
        decimals: usize,
        unit: &'static str,
        off: Option<i32>,
    },
    /// [`FINE`] equal ratios from `min` to `max`; `off` as above.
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
            Self::Steps { step, .. } => v * step,
            Self::Ratio { min, max, .. } => min * (max / min).powf(v / f64::from(FINE)),
        }
    }

    fn off(self) -> Option<i32> {
        match self {
            Self::Steps { off, .. } | Self::Ratio { off, .. } => off,
            _ => None,
        }
    }

    pub fn text(self, v: i32) -> String {
        if self.off() == Some(v) {
            return "Off".into();
        }
        match self {
            Self::Names(names) => (usize::try_from(v).ok())
                .and_then(|i| names.get(i))
                .copied()
                .unwrap_or_default()
                .into(),
            Self::Percent => format!("{v}%"),
            Self::Steps { decimals, unit, .. } | Self::Ratio { decimals, unit, .. } => {
                let text = format!("{:.decimals$} {unit}", self.value(v));
                text.trim_end().into()
            }
        }
    }

    /// The int of `range` whose value is nearest.
    pub fn nearest(self, range: (i32, i32), value: f64) -> i32 {
        nearest_rising(range, value, |v| self.value(v))
    }

    /// A typed value as an int of `range`; a name by its first letters.
    pub fn parse(self, range: (i32, i32), text: &str) -> Option<i32> {
        let text = text.trim().to_lowercase();
        if let Self::Names(names) = self {
            let found = |n: &&str| n.to_lowercase().starts_with(&text);
            // A whole name first: "Class A" starts "Class AB" too.
            let whole = names.iter().position(|n| n.to_lowercase() == text);
            let i = whole.or_else(|| names.iter().position(found).filter(|_| !text.is_empty()));
            return i32::try_from(i?).ok();
        }
        if text == "off" && self.off().is_some() {
            return self.off();
        }
        let mut number = leading_number(&text)?;
        if matches!(self, Self::Percent) {
            number /= 100.0;
        }
        // Only the word turns it off: the end beside it is as near as a number gets.
        let (low, high) = range;
        let range = match self.off() {
            Some(off) if off == low => (low + 1, high),
            Some(off) if off == high => (low, high - 1),
            _ => range,
        };
        Some(self.nearest(range, number))
    }
}

const fn steps(step: f64, decimals: usize, unit: &'static str) -> Law {
    Law::Steps {
        step,
        decimals,
        unit,
        off: None,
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

const fn cut(min: f64, max: f64, off: i32) -> Law {
    Law::Ratio {
        min,
        max,
        decimals: 0,
        unit: "Hz",
        off: Some(off),
    }
}

const DB: Law = steps(0.1, 1, "dB");

pub const CHANNELS: [&str; 2] = ["Mono", "Stereo"];
pub const QUALITIES: [&str; 4] = ["1x", "2x", "4x", "8x"];
pub const ORDERS: [&str; 3] = ["Comp first", "Comp middle", "Tone last"];
pub const CLIPPERS: [&str; 7] = [
    "Off",
    "Soft",
    "Medium",
    "Hard",
    "Asymmetric",
    "Class A",
    "Triode",
];
pub const MODELS: [&str; 4] = ["Modern", "British", "American", "Flat"];
pub const CLASSES: [&str; 4] = ["Off", "Class A", "Class AB", "Class B"];
pub const SWITCH: [&str; 2] = ["Off", "On"];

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
    Channels "channels" "Channels" 0..=1, 0, None, Law::Names(&CHANNELS);
    Quality "quality" "Oversampling" 0..=3, 1, None, Law::Names(&QUALITIES);
    Input "input" "Input gain" -240..=240, 0, Some(0), DB;
    LowCut "lowCut" "Low cut" 0..=1000, 584, None, cut(20.0, 500.0, 0);
    HighCut "highCut" "High cut" 0..=1000, 731, None, cut(1000.0, 20_000.0, 1000);
    OrderOf "order" "Order" 0..=2, 0, None, Law::Names(&ORDERS);
    GateThreshold "gateThreshold" "Gate threshold" -800..=0, -800, None, Law::Steps { step: 0.1, decimals: 1, unit: "dB", off: Some(-800) };
    GateHold "gateHold" "Gate hold" 0..=500, 50, None, steps(1.0, 0, "ms");
    GateRelease "gateRelease" "Gate release" 0..=1000, 667, None, ratio(1.0, 1000.0, 1, "ms");
    CompThreshold "compThreshold" "Compressor threshold" -600..=0, -200, None, DB;
    CompRatio "compRatio" "Compressor ratio" 10..=200, 10, None, steps(0.1, 1, ":1");
    CompMakeup "compMakeup" "Compressor makeup" -120..=240, 0, Some(0), DB;
    CompAttack "compAttack" "Compressor attack" 0..=1000, 333, None, ratio(0.1, 100.0, 1, "ms");
    CompRelease "compRelease" "Compressor release" 0..=1000, 500, None, ratio(10.0, 1000.0, 0, "ms");
    Pre1Type "pre1Type" "Preamp 1" 0..=6, 6, None, Law::Names(&CLIPPERS);
    Pre1Gain "pre1Gain" "Preamp 1 gain" 0..=1000, 300, None, steps(0.01, 2, "");
    Pre1Bias "pre1Bias" "Preamp 1 bias" -100..=100, 0, Some(0), steps(0.01, 2, "");
    Pre1Stages "pre1Stages" "Preamp 1 stages" 1..=4, 1, None, steps(1.0, 0, "");
    Pre2Type "pre2Type" "Preamp 2" 0..=6, 0, None, Law::Names(&CLIPPERS);
    Pre2Gain "pre2Gain" "Preamp 2 gain" 0..=1000, 300, None, steps(0.01, 2, "");
    Pre2Bias "pre2Bias" "Preamp 2 bias" -100..=100, 0, Some(0), steps(0.01, 2, "");
    ToneModel "toneModel" "Tone model" 0..=3, 1, None, Law::Names(&MODELS);
    Bass "bass" "Bass" 0..=200, 100, Some(100), Law::Percent;
    Mid "mid" "Middle" 0..=200, 100, Some(100), Law::Percent;
    Treble "treble" "Treble" 0..=200, 100, Some(100), Law::Percent;
    Presence "presence" "Presence" 0..=200, 100, Some(100), Law::Percent;
    PowerClass "powerClass" "Power amp" 0..=3, 2, None, Law::Names(&CLASSES);
    PowerDrive "powerDrive" "Power amp drive" 0..=100, 20, None, Law::Percent;
    Sag "sag" "Power amp sag" 0..=100, 30, None, Law::Percent;
    SatOn "satOn" "Saturator" 0..=1, 0, None, Law::Names(&SWITCH);
    SatLow "satLow" "Saturator low drive" 0..=100, 20, None, Law::Percent;
    SatMid "satMid" "Saturator middle drive" 0..=100, 20, None, Law::Percent;
    SatHigh "satHigh" "Saturator high drive" 0..=100, 20, None, Law::Percent;
    SatLowLevel "satLowLevel" "Saturator low level" 0..=200, 100, Some(100), Law::Percent;
    SatMidLevel "satMidLevel" "Saturator middle level" 0..=200, 100, Some(100), Law::Percent;
    SatHighLevel "satHighLevel" "Saturator high level" 0..=200, 100, Some(100), Law::Percent;
    SatLowSplit "satLowSplit" "Saturator low split" 0..=1000, 602, None, ratio(50.0, 500.0, 0, "Hz");
    SatHighSplit "satHighSplit" "Saturator high split" 0..=1000, 511, None, ratio(1000.0, 6000.0, 0, "Hz");
    Eq0 "eq0" "EQ 25 Hz" -120..=120, 0, Some(0), DB;
    Eq1 "eq1" "EQ 40 Hz" -120..=120, 0, Some(0), DB;
    Eq2 "eq2" "EQ 63 Hz" -120..=120, 0, Some(0), DB;
    Eq3 "eq3" "EQ 100 Hz" -120..=120, 0, Some(0), DB;
    Eq4 "eq4" "EQ 160 Hz" -120..=120, 0, Some(0), DB;
    Eq5 "eq5" "EQ 250 Hz" -120..=120, 0, Some(0), DB;
    Eq6 "eq6" "EQ 400 Hz" -120..=120, 0, Some(0), DB;
    Eq7 "eq7" "EQ 630 Hz" -120..=120, 0, Some(0), DB;
    Eq8 "eq8" "EQ 1 kHz" -120..=120, 0, Some(0), DB;
    Eq9 "eq9" "EQ 1.6 kHz" -120..=120, 0, Some(0), DB;
    Eq10 "eq10" "EQ 2.5 kHz" -120..=120, 0, Some(0), DB;
    Eq11 "eq11" "EQ 4 kHz" -120..=120, 0, Some(0), DB;
    Eq12 "eq12" "EQ 6.3 kHz" -120..=120, 0, Some(0), DB;
    Eq13 "eq13" "EQ 10 kHz" -120..=120, 0, Some(0), DB;
    Eq14 "eq14" "EQ 16 kHz" -120..=120, 0, Some(0), DB;
    Eq15 "eq15" "EQ 20 kHz" -120..=120, 0, Some(0), DB;
    Cabinet "cabinet" "Cabinet" 0..=13, 6, None, Law::Names(&cab::NAMES);
    Volume "volume" "Volume" -480..=240, 0, Some(0), DB;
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
    pub fn starts() -> Self {
        Self(std::array::from_fn(|k| SETTINGS[k].start))
    }

    fn int(&self, p: P) -> i32 {
        self.0[p as usize]
    }

    pub fn get(&self, p: P) -> f32 {
        LAWS[p as usize].value(self.int(p)) as f32
    }

    /// None where it is off.
    fn on(&self, p: P) -> Option<f32> {
        (LAWS[p as usize].off() != Some(self.int(p))).then(|| self.get(p))
    }

    /// What they give the engine.
    pub fn settings(&self) -> Settings {
        let preamp = |kind: P, gain: P, bias: P| PreampSettings {
            clipper: match self.int(kind) {
                1 => Some(Clipper::Soft),
                2 => Some(Clipper::Medium),
                3 => Some(Clipper::Hard),
                4 => Some(Clipper::Asymmetric),
                5 => Some(Clipper::ClassA),
                6 => Some(Clipper::Triode),
                _ => None,
            },
            gain: self.get(gain),
            bias: self.get(bias),
        };
        let index = |p: P| usize::try_from(self.int(p)).unwrap_or(0);
        Settings {
            stereo: self.int(P::Channels) != 0,
            oversampling: 1 << index(P::Quality).min(3),
            input_db: self.get(P::Input),
            low_cut: self.on(P::LowCut),
            high_cut: self.on(P::HighCut),
            order: match self.int(P::OrderOf) {
                1 => Order::CompMiddle,
                2 => Order::ToneLast,
                _ => Order::CompFirst,
            },
            gate_db: self.on(P::GateThreshold),
            gate_hold_ms: self.get(P::GateHold),
            gate_release_ms: self.get(P::GateRelease),
            comp_threshold_db: self.get(P::CompThreshold),
            comp_ratio: self.get(P::CompRatio),
            comp_makeup_db: self.get(P::CompMakeup),
            comp_attack_ms: self.get(P::CompAttack),
            comp_release_ms: self.get(P::CompRelease),
            preamp_1: preamp(P::Pre1Type, P::Pre1Gain, P::Pre1Bias),
            cascade: index(P::Pre1Stages).clamp(1, CASCADE),
            preamp_2: preamp(P::Pre2Type, P::Pre2Gain, P::Pre2Bias),
            model: match self.int(P::ToneModel) {
                0 => Model::Modern,
                1 => Model::British,
                2 => Model::American,
                _ => Model::Flat,
            },
            tone: [P::Bass, P::Mid, P::Treble].map(|p| self.get(p)),
            presence: self.get(P::Presence),
            power: match self.int(P::PowerClass) {
                1 => Some(Class::A),
                2 => Some(Class::AB),
                3 => Some(Class::B),
                _ => None,
            },
            power_drive: self.get(P::PowerDrive),
            sag: self.get(P::Sag),
            saturate: self.int(P::SatOn) != 0,
            sat_drives: [P::SatLow, P::SatMid, P::SatHigh].map(|p| self.get(p)),
            sat_levels: [P::SatLowLevel, P::SatMidLevel, P::SatHighLevel].map(|p| self.get(p)),
            sat_low_hz: self.get(P::SatLowSplit),
            sat_high_hz: self.get(P::SatHighSplit),
            eq_db: std::array::from_fn::<_, BANDS, _>(|k| self.0[P::Eq0 as usize + k] as f32 * 0.1),
            cab: index(P::Cabinet),
            output_db: self.get(P::Volume),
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
        assert_eq!(parse(P::Pre1Type as usize, "tri"), Some(6));
        assert_eq!(parse(P::GateThreshold as usize, "off"), Some(-800));
        assert_eq!(parse(P::Bass as usize, "loud"), None);
    }

    #[test]
    fn every_name_is_in_reach() {
        for (s, law) in SETTINGS.iter().zip(LAWS) {
            if let Law::Names(names) = law {
                assert_eq!(s.range, (0, names.len() as i32 - 1), "{}", s.id);
            }
        }
        assert_eq!(P::Eq15 as usize - P::Eq0 as usize, BANDS - 1);
    }
}
