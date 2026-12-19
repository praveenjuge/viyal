//! The window: sidebar, toolbar, grid and inspector in a split view, plus overlays.

pub mod dialogs;
pub mod grid;
pub mod icons;
pub mod inspector;
pub mod sidebar;
pub mod toolbar;

use rune::{Cx, El};
use rune_kit::Kit;
use rune_kit::shell::{PaneMotion, SplitView};

use crate::state::State;

/// Wraps a handler so its change lands at once: nothing in Viyal animates.
pub fn snap(f: impl Fn(&mut State) + 'static) -> impl Fn(&mut State, &mut rune::Tx) + 'static {
    move |s, tx| {
        tx.instant();
        f(s)
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let mut k = Kit::neutral(dark);
    // Popovers take the same soft edge as the grid card, not the kit's darker outline.
    k.metrics.popover = Some(rune_kit::PopoverMetrics { border_color: Some(k.c.border_weak), ..rune_kit::PopoverMetrics::kit(&k) });
    let mut layer = Vec::new();
    let toolbar = toolbar::toolbar(s, &k, &mut layer);
    let main = grid::grid(s, &k);
    let shell = SplitView::new(main)
        .sidebar(&s.sidebar_pane, |s: &mut State| &mut s.sidebar_pane, sidebar::sidebar(s, &k))
        .inspector(&s.inspector_pane, |s: &mut State| &mut s.inspector_pane, inspector::inspector(s, &k))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .pane_motion(PaneMotion::new().spring(rune::Spring::NONE))
        .build(&k)
        .key("shell");
    dialogs::dialogs(s, &k, &mut layer);
    let layer: Vec<El> = layer.into_iter().map(|el| el.transition(rune::Transition::none())).collect();
    rune_kit::root(shell, layer).on_paste(|s: &mut State, text, _| crate::actions::paste(s, text))
}
