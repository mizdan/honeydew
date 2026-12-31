//! A built-in plugin's editor on a phone held sideways: a whole panel would be a small one in the middle there, so full
//! screen its controls come in pages, each laid out for the room there is ([`Layout`]). The host says which page an
//! editor shows ([`show_page`]) before it opens it; else it is the panel ([`PagedEditor`]).

use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use lemon_small_fx::editor::FxEditor;
use lemon_small_fx::params::FxParams;
use lemon_small_fx::{Card, Control, Shared, Spec};
use nih_plug::prelude::{Editor, GuiContext, ParentWindowHandle};
use os_ui::Rect;

pub mod check;

/// The least a page needs, in editor pixels: a list of 14 down, three cards with lists and
/// knobs across.
const LEAST: (f32, f32) = (540.0, 270.0);

/// A page and its size in editor pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Page {
    /// Its place in the plugin's list of them.
    pub page: usize,
    pub size: (u32, u32),
}

impl Page {
    /// Page `page` in the shape of a room `width` by `height`, as large as shows it all.
    pub fn new(page: usize, width: f32, height: f32) -> Self {
        let aspect = (width / height.max(1.0)).clamp(0.5, 4.0);
        let h = LEAST.1.max(LEAST.0 / aspect);
        Self {
            page,
            size: ((h * aspect).round() as u32, h.round() as u32),
        }
    }

    /// From side to side, and from under the headings to over the hint well: where its cards go.
    pub fn room(&self) -> ((f32, f32), (f32, f32)) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        ((GAP, w - GAP), (TOP, h - 2.0 * GAP - HINT))
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pages of the editors about to open, by the host's id.
static NEXT: LazyLock<Mutex<HashMap<usize, Page>>> = LazyLock::new(Default::default);

/// Editor `id`, which opens next, shows `page` instead of the panel.
pub fn show_page(id: usize, page: Page) {
    lock(&NEXT).insert(id, page);
}

/// The page's description. The shared editor wants it for good, so each is made once.
// ponytail: one is kept per page and shape of screen, a few kilobytes each.
fn spec(panel: &'static Spec, laid_out: fn(Page) -> Spec, page: Page) -> &'static Spec {
    type Made = HashMap<(&'static str, Page), &'static Spec>;
    static MADE: LazyLock<Mutex<Made>> = LazyLock::new(Default::default);
    lock(&MADE)
        .entry((panel.name, page))
        .or_insert_with(|| Box::leak(Box::new(laid_out(page))))
}

/// The gaps between cards and at the panel's sides.
pub const GAP: f32 = 6.0;
/// The cards' top, under their headings.
pub const TOP: f32 = 26.0;
/// The hint well's height.
pub const HINT: f32 = 20.0;

/// A page being laid out.
#[derive(Default)]
pub struct Layout {
    pub cards: Vec<Card>,
    pub controls: Vec<Control>,
}

impl Layout {
    /// A row of cards over `x0..x1`, `y0..y1`, as wide as their shares.
    pub fn row<const N: usize>(
        &mut self,
        (x0, x1): (f32, f32),
        (y0, y1): (f32, f32),
        named: [(&'static str, f32); N],
    ) -> [Rect; N] {
        let room = x1 - x0 - GAP * (N - 1) as f32;
        let all: f32 = named.iter().map(|c| c.1).sum();
        let mut x = x0;
        named.map(|(heading, share)| {
            let end = x + room * share / all;
            self.cards.push(Card {
                x0: x,
                x1: end,
                y0,
                y1,
                heading,
            });
            let r = Rect::span(x, end, y0, y1);
            x = end + GAP;
            r
        })
    }

    /// Knobs (id, caption, whether they rest in the middle) in `columns` over `r`, row by row, in cells as tall as
    /// `rows` rows make them.
    pub fn knobs(
        &mut self,
        r: Rect,
        columns: usize,
        rows: usize,
        knobs: &[(&'static str, &'static str, bool)],
    ) {
        let (w, h) = (r.w / columns as f32, r.h / rows as f32);
        // The caption is 7 px under the dial and about 12 tall.
        let radius = (0.38 * w).min((h - 32.0) / 2.0).clamp(12.0, 32.0);
        for (i, &(id, caption, bipolar)) in knobs.iter().enumerate() {
            self.controls.push(Control::Knob {
                id,
                cx: (r.x + w * ((i % columns) as f32 + 0.5)).round(),
                cy: (r.y + h * ((i / columns) as f32 + 0.5) - 8.0).round(),
                r: radius,
                caption,
                bipolar,
            });
        }
    }

    /// A list whose first row is at `top`.
    pub fn list(&mut self, id: &'static str, x: f32, top: f32, names: &'static [&'static str]) {
        self.controls.push(Control::Choice { id, x, top, names });
    }

    /// The page: `panel` with these cards and controls, its hint well at the bottom up to `hint`.
    pub fn done(self, page: Page, hint: f32, panel: Spec) -> Spec {
        let bottom = page.size.1 as f32 - GAP;
        Spec {
            size: page.size,
            cards: self.cards.leak(),
            controls: self.controls.leak(),
            hint: Some(Rect::span(GAP, hint, bottom - HINT, bottom)),
            labels: &[],
            ..panel
        }
    }
}

/// `r` without its left `w`: beside a list.
pub fn beside(r: Rect, w: f32) -> Rect {
    Rect::span(r.x + w, r.right() - 4.0, r.y, r.bottom())
}

/// Where a list of `n` starts to be in the middle of `r`.
pub fn centred(r: Rect, n: usize) -> f32 {
    (r.cy() - 8.0 * n as f32).round()
}

/// The panel's editor, or a page's when the host asked for one.
pub struct PagedEditor {
    panel: &'static Spec,
    laid_out: fn(Page) -> Spec,
    params: Arc<FxParams>,
    shared: Arc<Shared>,
    scale: AtomicU32,
    /// The one opened last, which hears of the parameters.
    open: Mutex<Arc<FxEditor>>,
}

impl PagedEditor {
    pub fn new(
        panel: &'static Spec,
        laid_out: fn(Page) -> Spec,
        params: Arc<FxParams>,
        shared: Arc<Shared>,
    ) -> Self {
        let open = FxEditor::new(panel, params.clone(), shared.clone());
        Self {
            panel,
            laid_out,
            params,
            shared,
            scale: AtomicU32::new(1f32.to_bits()),
            open: Mutex::new(Arc::new(open)),
        }
    }

    fn opened(&self) -> Arc<FxEditor> {
        lock(&self.open).clone()
    }
}

impl Editor for PagedEditor {
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn Any + Send> {
        let id = match parent {
            ParentWindowHandle::X11Window(id) => id as usize,
            ParentWindowHandle::AppKitNsView(id) => id as usize,
            ParentWindowHandle::Win32Hwnd(id) => id as usize,
        };
        let page = lock(&NEXT).remove(&id);
        let spec = page.map_or(self.panel, |p| spec(self.panel, self.laid_out, p));
        let editor = Arc::new(FxEditor::new(
            spec,
            self.params.clone(),
            self.shared.clone(),
        ));
        editor.set_scale_factor(f32::from_bits(self.scale.load(Ordering::Relaxed)));
        *lock(&self.open) = editor.clone();
        editor.spawn(parent, context)
    }

    /// The panel's, which its rack card goes by.
    fn size(&self) -> (u32, u32) {
        self.panel.size
    }

    fn set_scale_factor(&self, factor: f32) -> bool {
        self.scale.store(factor.to_bits(), Ordering::Relaxed);
        true
    }

    fn param_value_changed(&self, id: &str, normalized: f32) {
        self.opened().param_value_changed(id, normalized);
    }

    fn param_modulation_changed(&self, id: &str, offset: f32) {
        self.opened().param_modulation_changed(id, offset);
    }

    fn param_values_changed(&self) {
        self.opened().param_values_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_the_rooms_shape() {
        for (w, h) in [(880.0, 400.0), (640.0, 400.0), (1200.0, 1000.0)] {
            let (pw, ph) = Page::new(0, w, h).size;
            assert!((pw as f32 / ph as f32 - w / h).abs() < 0.01, "{pw} {ph}");
            assert!(pw as f32 >= LEAST.0 - 1.0 && ph as f32 >= LEAST.1 - 1.0);
        }
    }
}
