//! The editor's layout, for the small effects' table-driven editor (`lemon_small_fx::editor`).

use lemon_small_fx::{Card, Control, Mark, Sound, Spec};
use os_ui::Rect;

use crate::settings::{self, BODIES, EXCITERS, PICKUPS, PREAMPS, SETTINGS, SHAPES};

pub const W: u32 = 640;
pub const H: u32 = 450;

const fn card(x0: f32, x1: f32, y0: f32, y1: f32, heading: &'static str) -> Card {
    Card {
        x0,
        x1,
        y0,
        y1,
        heading,
    }
}

const fn knob(id: &'static str, cx: f32, cy: f32, caption: &'static str) -> Control {
    Control::Knob {
        id,
        cx,
        cy,
        r: 14.0,
        caption,
        bipolar: false,
    }
}

const fn list(id: &'static str, x: f32, top: f32, names: &'static [&'static str]) -> Control {
    Control::Choice { id, x, top, names }
}

/// The bottom row's tiles: number `i` of five.
const fn tile(id: &'static str, i: usize, caption: &'static str) -> Control {
    let x0 = 8.0 + 126.0 * i as f32;
    Control::Tile {
        id,
        x0,
        y0: 370.0,
        x1: x0 + 120.0,
        y1: 412.0,
        caption,
    }
}

/// The rows of the knobs: two over the top cards, three over the others.
const TOP: [f32; 2] = [54.0, 114.0];
const LOW: [f32; 3] = [208.0, 264.0, 320.0];

static CARDS: [Card; 6] = [
    card(8.0, 340.0, 28.0, 158.0, "EXCITER"),
    card(346.0, 632.0, 28.0, 158.0, "RESONATOR"),
    card(8.0, 176.0, 186.0, 362.0, "BODY"),
    card(182.0, 344.0, 186.0, 362.0, "PICKUP"),
    card(350.0, 506.0, 186.0, 362.0, "PREAMP"),
    card(512.0, 632.0, 186.0, 362.0, "PLAYING"),
];

static CONTROLS: [Control; settings::COUNT] = [
    list("exciterType", 18.0, 38.0, &EXCITERS),
    knob("hardness", 106.0, TOP[0], "HARDNESS"),
    knob("contactPos", 158.0, TOP[0], "CONTACT"),
    knob("stiffness", 210.0, TOP[0], "STIFFNESS"),
    knob("strikeClick", 262.0, TOP[0], "CLICK"),
    knob("rosinGrit", 314.0, TOP[0], "GRIT"),
    knob("bowSpeed", 106.0, TOP[1], "BOW SPD"),
    knob("bowForce", 158.0, TOP[1], "BOW FRC"),
    knob("particleDensity", 210.0, TOP[1], "GRAINS"),
    knob("particleScatter", 262.0, TOP[1], "SCATTER"),
    list("resonatorType", 356.0, 38.0, &SHAPES),
    knob("decayTime", 454.0, TOP[0], "DECAY"),
    knob("brightness", 506.0, TOP[0], "BRIGHT"),
    knob("inharmonicity", 558.0, TOP[0], "INHARM"),
    knob("materialBalance", 606.0, TOP[0], "MATERIAL"),
    knob("beatingBloom", 454.0, TOP[1], "BLOOM"),
    knob("damperRelease", 506.0, TOP[1], "DAMPER"),
    knob("pitchDropAmount", 558.0, TOP[1], "DROP"),
    knob("pitchDropDecay", 606.0, TOP[1], "DROP MS"),
    list("bodyType", 18.0, 195.0, &BODIES),
    knob("bodySize", 146.0, LOW[0], "SIZE"),
    knob("bodyResonance", 146.0, LOW[1], "RING"),
    knob("bodyMix", 146.0, LOW[2], "MIX"),
    list("pickupType", 192.0, 195.0, &PICKUPS),
    knob("pickupPos", 314.0, LOW[0], "POSITION"),
    knob("pickupDrive", 314.0, LOW[1], "DRIVE"),
    knob("pickupTone", 314.0, LOW[2], "TONE"),
    list("preampMode", 360.0, 195.0, &PREAMPS),
    knob("preampDrive", 476.0, LOW[0], "DRIVE"),
    knob("preampTone", 476.0, LOW[1], "TONE"),
    knob("preampLevel", 476.0, LOW[2], "LEVEL"),
    knob("masterGain", 543.0, LOW[0], "VOLUME"),
    knob("polyphony", 601.0, LOW[0], "VOICES"),
    knob("rollRate", 543.0, LOW[1], "ROLL"),
    knob("strumTime", 601.0, LOW[1], "STRUM"),
    knob("bendRange", 543.0, LOW[2], "BEND"),
    knob("aftertouch", 601.0, LOW[2], "TOUCH"),
    tile("morphTo", 0, "MORPH TO"),
    tile("morph", 1, "MORPH"),
    tile("prepObject", 2, "OBJECT"),
    tile("prepAmount", 3, "OBJ SIZE"),
    tile("prepPos", 4, "OBJ POS"),
];

pub static SPEC: Spec = Spec {
    name: "TopModel",
    word: "TOPMODEL",
    about: "Physical modelling synth by mtyas (GPL 3.0)",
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
    // Off the panel: the wordmark reads LEMON, and TopModel isn't Lemon Studio's. A knob's menu has About.
    mark: Mark {
        x: -1000.0,
        y: -1000.0,
        anchor: 0.0,
        stacked: false,
    },
    hint: Some(Rect::new(8.0, 420.0, 498.0, 22.0)),
    labels: &[(572.0, 426.0, "TOPMODEL BY MTYAS")],
    text: settings::text,
    parse: settings::parse,
    // The synth's sound is its plugin's (`crate::TopModel`), not an effect's.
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
