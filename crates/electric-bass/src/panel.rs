//! The editor's layout, for the small effects' table-driven editor (`lemon_small_fx::editor`).

use lemon_small_fx::{Card, Control, Mark, Sound, Spec};
use os_ui::Rect;

use crate::settings::{self, OVERLAPS, SETTINGS};

pub const W: u32 = 480;
pub const H: u32 = 234;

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

/// The knobs' rows.
const TOP: f32 = 54.0;
const LOW: f32 = 152.0;

static CARDS: [Card; 4] = [
    card(8.0, 268.0, 28.0, 98.0, "PLUCK"),
    card(274.0, 472.0, 28.0, 98.0, "PICKUPS"),
    card(8.0, 206.0, 126.0, 196.0, "STRING"),
    card(212.0, 472.0, 126.0, 196.0, "OUTPUT"),
];

static CONTROLS: [Control; settings::COUNT] = [
    knob("position", 40.0, TOP, "POSITION"),
    knob("finger", 96.0, TOP, "FINGER"),
    knob("velocity", 152.0, TOP, "VELOCITY"),
    list("legato", 194.0, 48.0, &OVERLAPS),
    knob("neck", 308.0, TOP, "NECK"),
    knob("bridge", 373.0, TOP, "BRIDGE"),
    knob("tone", 438.0, TOP, "TONE"),
    knob("sustain", 42.0, LOW, "SUSTAIN"),
    knob("brightness", 107.0, LOW, "BRIGHT"),
    knob("release", 172.0, LOW, "RELEASE"),
    knob("lowCut", 246.0, LOW, "LOW CUT"),
    knob("highCut", 310.0, LOW, "HIGH CUT"),
    knob("bendRange", 374.0, LOW, "BEND"),
    Control::Knob {
        id: "volume",
        cx: 438.0,
        cy: LOW,
        r: 14.0,
        caption: "VOLUME",
        bipolar: true,
    },
];

pub static SPEC: Spec = Spec {
    name: "Electric Bass",
    word: "ELECTRIC BASS",
    about: "Noteahead's physically modelled bass by Jussi Lind (GPL 3.0)",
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
    // Off the panel: the wordmark reads LEMON, and this isn't Lemon Studio's. A knob's menu has About.
    mark: Mark {
        x: -1000.0,
        y: -1000.0,
        anchor: 0.0,
        stacked: false,
    },
    hint: Some(Rect::new(8.0, 204.0, 330.0, 22.0)),
    labels: &[(408.0, 210.0, "BASS BY JUSSI LIND")],
    text: settings::text,
    parse: settings::parse,
    // The synth's sound is its plugin's (`crate::ElectricBass`), not an effect's.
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
