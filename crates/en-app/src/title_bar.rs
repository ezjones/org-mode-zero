//! The 44px top bar: the menu titles, a title and the window controls (gpui-kit's `TitleBar` draws those).
//!
//! On Windows GPUI ignores `start_window_move`; `TitleBar` marks its bar a
//! `WindowControlArea::Drag`, so every control placed inside must `occlude()`
//! or the OS would take its clicks as a caption drag.
use crate::theme::Palette;
use gpui_kit::component::{button::{Button, ButtonVariants as _}, Disableable as _, Icon, IconName, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const HEIGHT: f32 = 44.;

/// How much the bar can show at the window's width. Search gives way first (it shrinks on its own), then the
/// buttons' words, then the search field's text; no button is ever dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// Everything.
    Full,
    /// Capture, Agenda and Preview are icons; their tips still name them.
    Icons,
    /// And search is its icon alone.
    Tight,
}

impl Room {
    /// Below these window widths the menus, the toolbar and the window controls leave search too little room.
    const ICONS_BELOW: f32 = 1080.;
    const TIGHT_BELOW: f32 = 880.;

    pub fn of(window: &Window) -> Self {
        let w = f32::from(window.viewport_size().width);
        if w < Self::TIGHT_BELOW {
            Room::Tight
        } else if w < Self::ICONS_BELOW {
            Room::Icons
        } else {
            Room::Full
        }
    }
}

/// A square icon button for the bar. It occludes, so Windows does not treat clicks as a caption drag.
pub fn icon_button(id: impl Into<ElementId>, icon: IconName, on: bool, p: Palette) -> Stateful<Div> {
    let hover_bg = p.border;
    let hover_fg = p.fg;
    div()
        .id(id)
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(px(5.))
        .cursor_pointer()
        .text_color(if on { p.accent } else { p.muted })
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(Icon::new(icon).size(px(16.)))
}

/// What the title's search button needs: its key label, its hover tip and what a click does.
pub struct Search {
    pub key: Option<SharedString>,
    pub tip: SharedString,
    pub on_click: Box<dyn Fn(&mut Window, &mut App)>,
}

/// The one top bar: `left` (the menu titles; each occludes) at the left, `title` in the remaining
/// space (it yields and ellipsizes when narrow, see `Room`), the window controls at the right (drawn by `TitleBar`).
/// Empty bar space is the caption-drag area.
pub fn render(title: impl Into<SharedString>, left: impl IntoElement, right: Option<AnyElement>, search: Option<Search>, room: Room, p: Palette) -> TitleBar {
    let title: SharedString = title.into();
    let tight = room == Room::Tight;
    let plain = || {
        div().debug_selector(|| "window-title".to_string()).min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(title.clone()).into_any_element()
    };
    // The title doubles as the way into search: a field-shaped button holding the title and the key.
    let middle = match search {
        None => plain(),
        Some(s) => {
            let (hover, tip) = (p.track, s.tip.clone());
            let p2 = p;
            div()
                .id("title-search")
                .debug_selector(|| "title-search".to_string())
                .occlude()
                .min_w_0()
                .w(px(if tight { 36. } else { 420. }))
                .h(px(28.))
                .px(px(10.))
                .flex()
                .items_center()
                .when(tight, |d| d.justify_center())
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(p.card_border)
                .bg(p.well)
                .cursor_pointer()
                .hover(move |d| d.bg(hover))
                .text_color(p.muted)
                .child(Icon::new(IconName::Search).size(px(14.)).flex_none())
                .when(!tight, |d| d.child(div().flex_1().min_w_0().flex().justify_center().child(plain())))
                .children(s.key.filter(|_| !tight).map(|k| div().flex_none().font_family(p.ui_mono_font).text_size(px(11.)).child(k)))
                .tooltip(move |_, cx| cx.new(|_| Tip { text: tip.clone(), p: p2 }).into())
                .on_click(move |_, window, cx| (s.on_click)(window, cx))
                .into_any_element()
        }
    };
    TitleBar::new()
        .h(px(HEIGHT))
        .bg(p.bg)
        .border_color(p.border)
        .child(
            div()
                .debug_selector(|| "top-bar".to_string())
                // Not `size_full`: the kit's bar is never narrower than its content asks for, and search asks for
                // 420 px. That pushed the window controls out of a narrow window. A width of 0 that grows asks
                // for nothing and still fills the bar.
                .w(px(0.))
                .flex_grow_1()
                .h_full()
                .flex()
                .items_center()
                .text_size(px(13.))
                .text_color(p.fg)
                .child(left)
                .child(
                    div().flex_1().min_w_0().px(px(if tight { 2. } else { 12. })).flex().justify_center().child(middle),
                )
                .children(right),
        )
}

/// Hover tip of the sidebar toggle.
struct Tip {
    text: SharedString,
    p: Palette,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .text_size(px(12.))
            .bg(self.p.bg)
            .text_color(self.p.fg)
            .border_1()
            .border_color(self.p.border)
            .rounded(px(4.))
            .child(self.text.clone())
    }
}

/// The sidebar toggle at the left end of the bar: 28px, filled (accent wash, panel icon) while the sidebar is
/// open, outline (muted, open-panel icon) while closed. Focusable, with a visible ring on keyboard focus. `run`
/// is called on click; the caller routes it through `Workspace::run_command`.
pub fn sidebar_toggle(
    open: bool,
    tip: String,
    focus: &FocusHandle,
    p: Palette,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let tip: SharedString = tip.into();
    let hover_bg = p.border;
    let ring = p.accent;
    div()
        .id("sidebar-toggle")
        .debug_selector(|| "sidebar-toggle".to_string())
        .occlude()
        .track_focus(&focus.clone().tab_stop(true))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .mx_1()
        .rounded(px(5.))
        .border_2()
        .border_color(gpui_kit::transparent_black())
        .cursor_pointer()
        .text_color(if open { p.accent } else { p.muted })
        .when(open, |d| d.bg(p.accent.opacity(0.15)))
        .hover(move |s| s.bg(hover_bg))
        .focus_visible(move |s| s.border_color(ring))
        .child(Icon::new(if open { IconName::PanelLeft } else { IconName::PanelLeftOpen }).size(px(16.)))
        .tooltip(move |_, cx| cx.new(|_| Tip { text: tip.clone(), p }).into())
        .on_click(move |_, window, cx| run(window, cx))
}

/// The Preview button at the right end of the bar: icon and word (the icon alone without `words`), 6px rounded. Accent while the focused
/// file's reader is open, dimmed and inert when there is no file tab. `run` is routed by the caller
/// through `Workspace::run_command`.
pub fn preview_button(
    usable: bool,
    open: bool,
    words: bool,
    tip: String,
    p: Palette,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    let b = Button::new("preview-button")
        .debug_selector(|| "preview-button".to_string())
        .ghost()
        .tab_stop(false)
        .occlude()
        .h(px(32.))
        .px(px(if words { 12. } else { 8. }))
        .rounded(px(8.))
        .rounded_tr(px(0.))
        .rounded_br(px(0.))
        .text_color(if open { p.accent } else { p.muted })
        .when(open, |b| b.bg(p.accent.opacity(0.15)))
        .accessibility_label("Preview")
        .disabled(!usable)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(Icon::new(IconName::BookOpen).size(px(15.)))
                .children(words.then_some("Preview")),
        );
    if usable {
        b.cursor_pointer().tooltip(tip).on_click(move |_, window, cx| run(window, cx))
    } else {
        b.opacity(0.4)
    }
}
