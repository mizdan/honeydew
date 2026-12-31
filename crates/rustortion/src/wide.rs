//! The editor's pages on a phone held sideways ([`honeydew_paged_panel`]).

use honeydew_paged_panel::{GAP, Layout, Page, TOP, beside, centred};
use lemon_small_fx::Spec;
use os_ui::Rect;

use crate::cab;
use crate::panel::{self, list};
use crate::settings::{CHANNELS, CLASSES, CLIPPERS, MODELS, ORDERS, QUALITIES, SWITCH};

pub const PAGES: [&str; 4] = ["PREAMP", "DYNAMICS", "TONE", "EQ"];

pub fn laid_out(page: Page) -> Spec {
    let ((left, right), rows) = page.room();
    let mut hint = right;
    let mut l = Layout::default();
    match PAGES[page.page] {
        "PREAMP" => {
            let cards = [("INPUT", 1.0), ("PREAMP 1", 1.1), ("PREAMP 2", 1.1)];
            let [input, one, two] = l.row((left, right), rows, cards);
            let top = centred(input, 7);
            l.controls.extend([
                list("channels", input.x + 10.0, top, &CHANNELS),
                list("quality", input.x + 10.0, top + 48.0, &QUALITIES),
                list("pre1Type", one.x + 10.0, top, &CLIPPERS),
                list("pre2Type", two.x + 10.0, top, &CLIPPERS),
            ]);
            l.knobs(
                beside(input, 66.0),
                1,
                3,
                &[
                    ("input", "GAIN", true),
                    ("lowCut", "LOW CUT", false),
                    ("highCut", "HIGH CUT", false),
                ],
            );
            l.knobs(
                beside(one, 88.0),
                1,
                3,
                &[
                    ("pre1Gain", "GAIN", false),
                    ("pre1Bias", "BIAS", true),
                    ("pre1Stages", "STAGES", false),
                ],
            );
            l.knobs(
                beside(two, 88.0),
                1,
                3,
                &[("pre2Gain", "GAIN", false), ("pre2Bias", "BIAS", true)],
            );
        }
        "DYNAMICS" => {
            let cards = [
                ("GATE AND ORDER", 1.45),
                ("COMPRESSOR", 1.2),
                ("SATURATOR", 1.9),
            ];
            let [gate, comp, sat] = l.row((left, right), rows, cards);
            l.controls
                .push(list("order", gate.x + 10.0, centred(gate, 3), &ORDERS));
            l.knobs(
                beside(gate, 96.0),
                1,
                3,
                &[
                    ("gateThreshold", "GATE", false),
                    ("gateHold", "HOLD", false),
                    ("gateRelease", "RELEASE", false),
                ],
            );
            l.knobs(
                beside(comp, 4.0),
                2,
                3,
                &[
                    ("compThreshold", "THRESH", false),
                    ("compRatio", "RATIO", false),
                    ("compAttack", "ATTACK", false),
                    ("compRelease", "RELEASE", false),
                    ("compMakeup", "MAKEUP", true),
                ],
            );
            let knobs = beside(sat, 4.0);
            l.knobs(
                knobs,
                3,
                3,
                &[
                    ("satLow", "LOW", false),
                    ("satMid", "MID", false),
                    ("satHigh", "HIGH", false),
                    ("satLowLevel", "LOW LVL", true),
                    ("satMidLevel", "MID LVL", true),
                    ("satHighLevel", "HIGH LVL", true),
                    ("satLowSplit", "LOW SPLIT", false),
                    ("satHighSplit", "HIGH SPLIT", false),
                ],
            );
            // In the cell the knobs leave.
            let cell = Rect::span(
                knobs.x + knobs.w * 2.0 / 3.0,
                knobs.right(),
                knobs.y + knobs.h * 2.0 / 3.0,
                knobs.bottom(),
            );
            l.controls
                .push(list("satOn", cell.cx() - 18.0, centred(cell, 2), &SWITCH));
        }
        "TONE" => {
            // The cabinet's list needs the whole height: the hint stops short of it.
            let x = (right - (right - left) * 0.34).round();
            hint = x - GAP;
            let cards = [("TONE", 1.4), ("POWER AMP", 1.0)];
            let [tone, power] = l.row((left, hint), rows, cards);
            let [cabinet] = l.row(
                (x, right),
                (TOP, page.size.1 as f32 - GAP),
                [("CABINET", 1.0)],
            );
            let top = centred(tone, 4);
            l.controls.extend([
                list("toneModel", tone.x + 10.0, top, &MODELS),
                list("powerClass", power.x + 10.0, top, &CLASSES),
                list(
                    "cabinet",
                    cabinet.x + 10.0,
                    centred(cabinet, cab::NAMES.len()),
                    &cab::NAMES,
                ),
            ]);
            l.knobs(
                beside(tone, 80.0),
                2,
                2,
                &[
                    ("bass", "BASS", true),
                    ("mid", "MID", true),
                    ("treble", "TREBLE", true),
                    ("presence", "PRES", true),
                ],
            );
            l.knobs(
                beside(power, 78.0),
                1,
                2,
                &[("powerDrive", "DRIVE", false), ("sag", "SAG", false)],
            );
            l.knobs(beside(cabinet, 116.0), 1, 1, &[("volume", "VOLUME", false)]);
        }
        _ => {
            let [eq] = l.row((left, right), rows, [("EQUALIZER", 1.0)]);
            let bands = panel::bands();
            let step = (eq.w - 12.0) / bands.len() as f32;
            for (i, (id, label)) in bands.into_iter().enumerate() {
                let x = (eq.x + 6.0 + step * (i as f32 + 0.5)).round();
                l.controls
                    .push(panel::fader(id, x, eq.y + 32.0, eq.bottom() - 16.0, label));
            }
        }
    }
    l.done(page, hint, panel::spec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_on_one_page_and_none_overlap() {
        honeydew_paged_panel::check::pages(&panel::SPEC, PAGES.len(), laid_out);
    }
}
