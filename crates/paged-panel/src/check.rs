//! What the plugins' tests ask of their panels and pages.

use lemon_small_fx::view::{self, Target};
use lemon_small_fx::{Card, Control, Spec};
use os_ui::Rect;

use crate::Page;

/// The controls are on the panel, and no two overlap.
pub fn apart(spec: &'static Spec) {
    let (w, h) = spec.size;
    let params = lemon_small_fx::params::FxParams::new(spec);
    let vals = os_plugkit::vals::Vals::new(&params, params.live.clone(), None);
    let mut canvas = os_ui::Canvas::new(w, h, 1.0).unwrap();
    let state = Default::default();
    let palette = os_plugkit::palette();
    let hits = view::paint(spec, &mut canvas, &palette, &vals, &state, "");
    let on_panel = |r: &Rect| r.x >= 0.0 && r.right() <= w as f32 && r.bottom() <= h as f32;
    for (i, a) in hits.iter().enumerate() {
        if a.t == Target::Logo {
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

/// From a 4:3 screen to a very long one, every setting of `panel` is on one of the `count` pages, none overlap, and the
/// knobs are in their cards with their captions.
pub fn pages(panel: &Spec, count: usize, laid_out: fn(Page) -> Spec) {
    for aspect in [1.2, 1.5, 1.8, 2.07, 2.4] {
        let pages: Vec<&'static Spec> = (0..count)
            .map(|k| -> &'static Spec {
                Box::leak(Box::new(laid_out(Page::new(k, 1000.0 * aspect, 1000.0))))
            })
            .collect();
        for s in panel.settings {
            let controls = pages.iter().flat_map(|p| p.controls);
            assert_eq!(controls.filter(|c| c.id() == s.id).count(), 1, "{}", s.id);
        }
        for page in pages {
            apart(page);
            for a in page.controls {
                let Control::Knob { id, cx, cy, r, .. } = *a else {
                    continue;
                };
                let inside = |c: &&Card| {
                    c.x0 <= cx - r && cx + r <= c.x1 && c.y0 <= cy - r && cy + r + 19.0 <= c.y1
                };
                assert_eq!(page.cards.iter().filter(inside).count(), 1, "{id} {aspect}");
            }
        }
    }
}
