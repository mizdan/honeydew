//! The editor's layout, for the small effects' table-driven editor (`lemon_small_fx::editor`).

use lemon_small_fx::{Card, Control, Mark, Sound, Spec};
use os_ui::{Color, Rect};

use crate::cab;
use crate::settings::{
    self, CHANNELS, CLASSES, CLIPPERS, MODELS, ORDERS, QUALITIES, SETTINGS, SWITCH,
};

pub const W: u32 = 640;
pub const H: u32 = 640;

const fn card(x0: f32, x1: f32, y0: f32, y1: f32, heading: &'static str) -> Card {
    Card {
        x0,
        x1,
        y0,
        y1,
        heading,
    }
}

const fn dial(id: &'static str, cx: f32, cy: f32, caption: &'static str, bipolar: bool) -> Control {
    Control::Knob {
        id,
        cx,
        cy,
        r: 14.0,
        caption,
        bipolar,
    }
}

const fn knob(id: &'static str, cx: f32, cy: f32, caption: &'static str) -> Control {
    dial(id, cx, cy, caption, false)
}

/// A knob that does nothing in its middle.
const fn middle(id: &'static str, cx: f32, cy: f32, caption: &'static str) -> Control {
    dial(id, cx, cy, caption, true)
}

const fn list(id: &'static str, x: f32, top: f32, names: &'static [&'static str]) -> Control {
    Control::Choice { id, x, top, names }
}

/// Fader `i` of the equalizer.
const fn band(id: &'static str, i: usize, label: &'static str) -> Control {
    Control::Fader {
        id,
        x: 28.0 + 26.8 * i as f32,
        top: 528.0,
        bot: 594.0,
        label,
        col: BAND,
        bipolar: true,
        marks: &[0.5],
    }
}

/// Lemon, as the knobs.
const BAND: Color = Color::rgb(0xffe066);

/// The rows of the knobs, by the row of their cards.
const TOP: [f32; 2] = [54.0, 114.0];
const MID: [f32; 2] = [212.0, 272.0];
const LOW: [f32; 2] = [370.0, 430.0];

static CARDS: [Card; 10] = [
    card(8.0, 192.0, 28.0, 158.0, "INPUT"),
    card(198.0, 412.0, 28.0, 158.0, "PREAMP 1"),
    card(418.0, 632.0, 28.0, 158.0, "PREAMP 2"),
    card(8.0, 176.0, 186.0, 316.0, "GATE AND ORDER"),
    card(182.0, 340.0, 186.0, 316.0, "COMPRESSOR"),
    card(346.0, 510.0, 186.0, 316.0, "TONE"),
    card(516.0, 632.0, 186.0, 316.0, "POWER AMP"),
    card(8.0, 456.0, 344.0, 474.0, "SATURATOR"),
    card(8.0, 456.0, 502.0, 604.0, "EQUALIZER"),
    card(462.0, 632.0, 344.0, 604.0, "CABINET"),
];

static CONTROLS: [Control; settings::COUNT] = [
    list("channels", 18.0, 38.0, &CHANNELS),
    list("quality", 18.0, 86.0, &QUALITIES),
    middle("input", 112.0, TOP[0], "GAIN"),
    knob("lowCut", 112.0, TOP[1], "LOW CUT"),
    knob("highCut", 164.0, TOP[1], "HIGH CUT"),
    list("order", 18.0, 256.0, &ORDERS),
    knob("gateThreshold", 38.0, MID[0], "GATE"),
    knob("gateHold", 92.0, MID[0], "HOLD"),
    knob("gateRelease", 146.0, MID[0], "RELEASE"),
    knob("compThreshold", 210.0, MID[0], "THRESH"),
    knob("compRatio", 261.0, MID[0], "RATIO"),
    middle("compMakeup", 312.0, MID[0], "MAKEUP"),
    knob("compAttack", 210.0, MID[1], "ATTACK"),
    knob("compRelease", 261.0, MID[1], "RELEASE"),
    list("pre1Type", 208.0, 38.0, &CLIPPERS),
    knob("pre1Gain", 326.0, TOP[0], "GAIN"),
    middle("pre1Bias", 382.0, TOP[0], "BIAS"),
    knob("pre1Stages", 326.0, TOP[1], "STAGES"),
    list("pre2Type", 428.0, 38.0, &CLIPPERS),
    knob("pre2Gain", 546.0, TOP[0], "GAIN"),
    middle("pre2Bias", 602.0, TOP[0], "BIAS"),
    list("toneModel", 356.0, 196.0, &MODELS),
    middle("bass", 440.0, MID[0], "BASS"),
    middle("mid", 486.0, MID[0], "MID"),
    middle("treble", 440.0, MID[1], "TREBLE"),
    middle("presence", 486.0, MID[1], "PRES"),
    list("powerClass", 526.0, 196.0, &CLASSES),
    knob("powerDrive", 608.0, MID[0], "DRIVE"),
    knob("sag", 608.0, MID[1], "SAG"),
    list("satOn", 18.0, 354.0, &SWITCH),
    knob("satLow", 110.0, LOW[0], "LOW"),
    knob("satMid", 180.0, LOW[0], "MID"),
    knob("satHigh", 250.0, LOW[0], "HIGH"),
    middle("satLowLevel", 110.0, LOW[1], "LOW LVL"),
    middle("satMidLevel", 180.0, LOW[1], "MID LVL"),
    middle("satHighLevel", 250.0, LOW[1], "HIGH LVL"),
    knob("satLowSplit", 340.0, LOW[0], "LOW SPLIT"),
    knob("satHighSplit", 340.0, LOW[1], "HIGH SPLIT"),
    band("eq0", 0, "25"),
    band("eq1", 1, "40"),
    band("eq2", 2, "63"),
    band("eq3", 3, "100"),
    band("eq4", 4, "160"),
    band("eq5", 5, "250"),
    band("eq6", 6, "400"),
    band("eq7", 7, "630"),
    band("eq8", 8, "1k"),
    band("eq9", 9, "1.6k"),
    band("eq10", 10, "2.5k"),
    band("eq11", 11, "4k"),
    band("eq12", 12, "6.3k"),
    band("eq13", 13, "10k"),
    band("eq14", 14, "16k"),
    band("eq15", 15, "20k"),
    list("cabinet", 472.0, 356.0, &cab::NAMES),
    knob("volume", 606.0, 370.0, "VOLUME"),
];

pub static SPEC: Spec = Spec {
    name: "Rustortion",
    word: "RUSTORTION",
    about: "Guitar and bass amp by OpenSauce (MIT)",
    settings: &SETTINGS,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    blank: None,
    locate: None,
    size: (W, H),
    cards: &CARDS,
    controls: &CONTROLS,
    display: None,
    // Off the panel: the wordmark reads LEMON, and Rustortion isn't Lemon Studio's. A knob's menu has About.
    mark: Mark {
        x: -1000.0,
        y: -1000.0,
        anchor: 0.0,
        stacked: false,
    },
    hint: Some(Rect::new(8.0, 611.0, 448.0, 22.0)),
    labels: &[(547.0, 617.0, "RUSTORTION BY OPENSAUCE")],
    text: settings::text,
    parse: settings::parse,
    // The sound is the plugin's (`crate::Rustortion`): the small effects' own holds fewer settings.
    sound: |_, _| Box::new(NoSound),
    rings: true,
};

struct NoSound;

impl Sound for NoSound {
    fn set(&mut self, _: &[i32]) {}
    fn set_sample_rate(&mut self, _: u32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _: &mut [f32], _: &mut [f32]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_one_control_and_none_overlap() {
        for s in &SETTINGS {
            let controls = CONTROLS.iter().filter(|c| c.id() == s.id);
            assert_eq!(controls.count(), 1, "{}", s.id);
        }
        let params = lemon_small_fx::params::FxParams::new(&SPEC);
        let vals = os_plugkit::vals::Vals::new(&params, params.live.clone(), None);
        let mut canvas = os_ui::Canvas::new(W, H, 1.0).unwrap();
        let state = Default::default();
        let palette = os_plugkit::palette();
        let hits = lemon_small_fx::view::paint(&SPEC, &mut canvas, &palette, &vals, &state, "");
        let on_panel = |r: &Rect| r.x >= 0.0 && r.right() <= W as f32 && r.bottom() <= H as f32;
        for (i, a) in hits.iter().enumerate() {
            if a.t == lemon_small_fx::view::Target::Logo {
                continue;
            }
            assert!(on_panel(&a.r), "{a:?}");
            for b in &hits[i + 1..] {
                let apart = a.r.right() <= b.r.x
                    || b.r.right() <= a.r.x
                    || a.r.bottom() <= b.r.y
                    || b.r.bottom() <= a.r.y;
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
}
