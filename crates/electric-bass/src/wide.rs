//! The editor on a phone held sideways ([`honeydew_paged_panel`]): all of it on one page.

use honeydew_paged_panel::{Layout, Page, TOP, beside, centred};
use lemon_small_fx::Spec;

use crate::panel;
use crate::settings::OVERLAPS;

pub const PAGES: [&str; 1] = ["BASS"];

pub fn laid_out(page: Page) -> Spec {
    let (across, (top, bottom)) = page.room();
    // Two rows of cards, the lower one's headings between them.
    let tall = (bottom - top - TOP) / 2.0;
    let (upper, lower) = ((top, top + tall), (bottom - tall, bottom));
    let mut l = Layout::default();
    let [pluck, pickups] = l.row(across, upper, [("PLUCK", 1.4), ("PICKUPS", 1.0)]);
    let [string, output] = l.row(across, lower, [("STRING", 1.0), ("OUTPUT", 1.33)]);
    l.list("legato", pluck.x + 10.0, centred(pluck, 2), &OVERLAPS);
    l.knobs(
        beside(pluck, 80.0),
        3,
        1,
        &[
            ("position", "POSITION", false),
            ("finger", "FINGER", false),
            ("velocity", "VELOCITY", false),
        ],
    );
    l.knobs(
        beside(pickups, 4.0),
        3,
        1,
        &[
            ("neck", "NECK", false),
            ("bridge", "BRIDGE", false),
            ("tone", "TONE", false),
        ],
    );
    l.knobs(
        beside(string, 4.0),
        3,
        1,
        &[
            ("sustain", "SUSTAIN", false),
            ("brightness", "BRIGHT", false),
            ("release", "RELEASE", false),
        ],
    );
    l.knobs(
        beside(output, 4.0),
        4,
        1,
        &[
            ("lowCut", "LOW CUT", false),
            ("highCut", "HIGH CUT", false),
            ("bendRange", "BEND", false),
            ("volume", "VOLUME", true),
        ],
    );
    l.done(page, across.1, panel::spec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_on_the_page_and_none_overlap() {
        honeydew_paged_panel::check::pages(&panel::SPEC, PAGES.len(), laid_out);
    }
}
