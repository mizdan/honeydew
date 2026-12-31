//! The editor's pages on a phone held sideways ([`honeydew_paged_panel`]).

use honeydew_paged_panel::{Layout, Page, beside, centred};
use lemon_small_fx::{Control, Spec};
use os_ui::Rect;

use crate::panel;
use crate::settings::{BODIES, EXCITERS, PICKUPS, PREAMPS, SHAPES};

pub const PAGES: [&str; 4] = ["EXCITER", "RESONATOR", "BODY", "PLAYING"];

/// Tiles (id, caption), which say their values, one under the other in the card `r`: as tall as three would be.
fn tiles(l: &mut Layout, r: Rect, tiles: &[(&'static str, &'static str)]) {
    let step = (r.h - 6.0) / 3.0;
    for (i, &(id, caption)) in tiles.iter().enumerate() {
        let y0 = (r.y + 6.0 + step * i as f32).round();
        l.controls.push(Control::Tile {
            id,
            x0: r.x + 6.0,
            y0,
            x1: r.right() - 6.0,
            y1: (y0 + step - 6.0).round(),
            caption,
        });
    }
}

pub fn laid_out(page: Page) -> Spec {
    let (across, rows) = page.room();
    let mut l = Layout::default();
    match PAGES[page.page] {
        "EXCITER" => {
            let [r] = l.row(across, rows, [("EXCITER", 1.0)]);
            l.list("exciterType", r.x + 10.0, centred(r, 4), &EXCITERS);
            l.knobs(
                beside(r, 70.0),
                5,
                2,
                &[
                    ("hardness", "HARDNESS", false),
                    ("contactPos", "CONTACT", false),
                    ("stiffness", "STIFFNESS", false),
                    ("strikeClick", "CLICK", false),
                    ("rosinGrit", "GRIT", false),
                    ("bowSpeed", "BOW SPEED", false),
                    ("bowForce", "BOW FORCE", false),
                    ("particleDensity", "GRAINS", false),
                    ("particleScatter", "SCATTER", false),
                ],
            );
        }
        "RESONATOR" => {
            let [r] = l.row(across, rows, [("RESONATOR", 1.0)]);
            l.list("resonatorType", r.x + 10.0, centred(r, 7), &SHAPES);
            l.knobs(
                beside(r, 100.0),
                4,
                2,
                &[
                    ("decayTime", "DECAY", false),
                    ("brightness", "BRIGHT", false),
                    ("inharmonicity", "INHARM", false),
                    ("materialBalance", "MATERIAL", false),
                    ("beatingBloom", "BLOOM", false),
                    ("damperRelease", "DAMPER", false),
                    ("pitchDropAmount", "DROP", false),
                    ("pitchDropDecay", "DROP TIME", false),
                ],
            );
        }
        "BODY" => {
            let cards = [("BODY", 1.0), ("PICKUP", 1.0), ("PREAMP", 1.0)];
            let [body, pickup, preamp] = l.row(across, rows, cards);
            l.list("bodyType", body.x + 10.0, centred(body, 10), &BODIES);
            l.list("pickupType", pickup.x + 10.0, centred(pickup, 5), &PICKUPS);
            l.list("preampMode", preamp.x + 10.0, centred(preamp, 7), &PREAMPS);
            l.knobs(
                beside(body, 108.0),
                1,
                3,
                &[
                    ("bodySize", "SIZE", false),
                    ("bodyResonance", "RING", false),
                    ("bodyMix", "MIX", false),
                ],
            );
            l.knobs(
                beside(pickup, 108.0),
                1,
                3,
                &[
                    ("pickupPos", "POSITION", false),
                    ("pickupDrive", "DRIVE", false),
                    ("pickupTone", "TONE", false),
                ],
            );
            l.knobs(
                beside(preamp, 108.0),
                1,
                3,
                &[
                    ("preampDrive", "DRIVE", false),
                    ("preampTone", "TONE", false),
                    ("preampLevel", "LEVEL", false),
                ],
            );
        }
        _ => {
            let cards = [("PLAYING", 1.6), ("MORPH", 1.0), ("OBJECT", 1.0)];
            let [playing, morph, object] = l.row(across, rows, cards);
            l.knobs(
                beside(playing, 4.0),
                3,
                2,
                &[
                    ("masterGain", "VOLUME", false),
                    ("polyphony", "VOICES", false),
                    ("bendRange", "BEND", false),
                    ("rollRate", "ROLL", false),
                    ("strumTime", "STRUM", false),
                    ("aftertouch", "TOUCH", false),
                ],
            );
            tiles(
                &mut l,
                morph,
                &[("morphTo", "MORPH TO"), ("morph", "MORPH")],
            );
            tiles(
                &mut l,
                object,
                &[
                    ("prepObject", "OBJECT"),
                    ("prepAmount", "SIZE"),
                    ("prepPos", "POSITION"),
                ],
            );
        }
    }
    l.done(page, across.1, panel::spec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_on_one_page_and_none_overlap() {
        honeydew_paged_panel::check::pages(&panel::SPEC, PAGES.len(), laid_out);
    }
}
