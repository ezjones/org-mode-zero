//! The centre as a gpui-component dock: one `TabPanel` per open file, a tab-bar skin over the dock's drag, drop
//! and split machinery. Ported from ezwrite's `dock.rs`; a tab holds one `OrgEditor`.
use std::{cell::{Cell, RefCell}, collections::HashMap, path::{Path, PathBuf}, rc::Rc};

use en_editor::OrgEditor;
use gpui_kit::base::Placement;
use gpui_kit::component::dock::{
    BasePanel, DockAreaRenderer, DragPanel, DropIndicator, Panel, PanelEvent, PanelHandle, PanelId, TabGroupContext,
    TabGroupRenderer,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::{pane_motion::{self, ScrimFades}, agenda_view::AgendaView, collect_view::CollectView, export_preview::ExportPreview, outline_pane::OutlinePane, settings_page::SettingsPage, tab_motion::{Leaving, TabMotion, DIRTY}, tab_strip, theme::Palette, workspace::Workspace};

pub const TAB_BAR_H: f32 = 34.;

/// Each pane's bounds as last painted, by node. Writing it asks for no frame.
pub(crate) type PaneBounds = Rc<RefCell<HashMap<u64, Rc<Cell<Bounds<Pixels>>>>>>;

/// The panes drawn under a scrim, by node. Written by `Workspace::sync_panes`.
pub(crate) type Dimmed = Rc<RefCell<Vec<u64>>>;

/// What a tab shows. Part B adds variants.
#[derive(Clone)]
pub enum TabContent {
    Editor(Entity<OrgEditor>),
    Settings(Entity<SettingsPage>),
    Collect(Entity<CollectView>),
    Agenda(Entity<AgendaView>),
    Outline(Entity<OutlinePane>),
    /// The export reader.
    Preview(Entity<ExportPreview>),
}

impl TabContent {
    /// The file editor, if this tab is one.
    pub fn editor(&self) -> Option<&Entity<OrgEditor>> {
        match self {
            TabContent::Editor(e) => Some(e),
            _ => None,
        }
    }

    pub fn title(&self, cx: &App) -> SharedString {
        match self {
            TabContent::Editor(e) => {
                let e = e.read(cx);
                let mut name = e.path(cx).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if e.is_dirty(cx) {
                    name.push_str(" \u{2022}");
                }
                name.into()
            }
            TabContent::Settings(_) => "Settings".into(),
            TabContent::Collect(c) => c.read(cx).title(),
            TabContent::Agenda(a) => a.read(cx).title().into(),
            TabContent::Outline(_) => "Outline".into(),
            TabContent::Preview(r) => r.read(cx).title(),
        }
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            TabContent::Editor(e) => e.read(cx).focus_handle().clone(),
            TabContent::Settings(s) => s.read(cx).focus.clone(),
            TabContent::Collect(c) => c.read(cx).focus.clone(),
            TabContent::Agenda(a) => a.read(cx).focus.clone(),
            TabContent::Outline(o) => o.read(cx).focus.clone(),
            TabContent::Preview(r) => r.read(cx).focus.clone(),
        }
    }

    fn view(&self) -> AnyElement {
        match self {
            TabContent::Editor(e) => e.clone().into_any_element(),
            TabContent::Settings(s) => s.clone().into_any_element(),
            TabContent::Collect(c) => c.clone().into_any_element(),
            TabContent::Agenda(a) => a.clone().into_any_element(),
            TabContent::Outline(o) => o.clone().into_any_element(),
            TabContent::Preview(r) => r.clone().into_any_element(),
        }
    }
}

/// One tab of the dock: a file's editor, or a page such as Settings.
pub struct TabPanel {
    pub content: TabContent,
    /// The file of an editor tab; `None` for other tabs.
    pub path: Option<PathBuf>,
    pub focus: FocusHandle,
    /// Replaces the content's title (the show-both tab: `<name> (on disk)`).
    pub title_override: Option<SharedString>,
    _subs: Vec<Subscription>,
}

impl TabPanel {
    pub fn new(
        content: TabContent,
        path: Option<PathBuf>,
        ws: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let me = cx.entity_id();
        let in_ = cx.on_focus_in(&focus, window, move |_, _, cx| {
            // Deferred: never update the workspace from inside our own focus path.
            let ws = ws.clone();
            cx.defer(move |cx| {
                ws.update(cx, |w, cx| w.panel_focused(me, cx)).ok();
            });
        });
        // Focus on the tab itself goes to the editor.
        let on = cx.on_focus(&focus, window, |this, window, cx| {
            let h = this.content.focus_handle(cx);
            h.focus(window, cx);
        });
        let mut subs = vec![in_, on];
        // The title reads the buffer, so it repaints on the buffer's say-so: a save or rename made through another view.
        if let TabContent::Editor(e) = &content {
            let buffer = e.read(cx).buffer().clone();
            subs.push(cx.subscribe(&buffer, |_, _, ev: &en_editor::BufferEvent, cx| {
                // An edit already repaints every view; typing adds no work here.
                if matches!(ev, en_editor::BufferEvent::Saved | en_editor::BufferEvent::PathChanged) {
                    cx.notify();
                }
            }));
        }
        // The reader's title follows its file and heading.
        if let TabContent::Preview(r) = &content {
            subs.push(cx.observe(r, |_, _, cx| cx.notify()));
        }
        TabPanel { content, path, focus, title_override: None, _subs: subs }
    }

    /// The file of an editor tab.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The tab's editor, if it is a file tab.
    pub fn editor(&self) -> Option<&Entity<OrgEditor>> {
        self.content.editor()
    }

    fn shown_title(&self, cx: &App) -> SharedString {
        self.title_override.clone().unwrap_or_else(|| self.content.title(cx))
    }

    pub fn label(&self, cx: &App) -> String {
        self.shown_title(cx).to_string()
    }
}

impl BasePanel for TabPanel {
    fn panel_name(&self) -> &'static str {
        "Tab"
    }
}

impl EventEmitter<PanelEvent> for TabPanel {}

impl Focusable for TabPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for TabPanel {
    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        Some(self.shown_title(cx))
    }

    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shown_title(cx)
    }
}

impl Render for TabPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("tab-body")
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .child(self.content.view())
    }
}

/// The dock's appearance: the tab bar and hairlines. `palette` is refreshed by the workspace each frame.
pub struct Skin {
    pub palette: Rc<Cell<Palette>>,
    /// Zen: the tab strip is not drawn. Set by the workspace.
    pub zen: Rc<Cell<bool>>,
    /// The tab's x button closes through the workspace, which saves or asks first.
    pub ws: WeakEntity<Workspace>,
    pub(crate) motion: TabMotion,
    pub(crate) bounds: PaneBounds,
    pub(crate) dimmed: Dimmed,
    pub(crate) fades: ScrimFades,
}

impl DockAreaRenderer for Skin {
    fn frame(&self, _: &mut Window, _: &mut App) -> Stateful<Div> {
        div().id("dock-area")
    }

    fn split_frame(
        &self,
        node: gpui_kit::base::dock::NodeId,
        _: Axis,
        _: &mut Window,
        _: &mut App,
    ) -> Stateful<Div> {
        div().id(("dock-split-frame", node.as_u64())).bg(self.palette.get().bg)
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Groups { palette: self.palette.clone(), zen: self.zen.clone(), ws: self.ws.clone(), motion: self.motion.clone(), bounds: self.bounds.clone(), dimmed: self.dimmed.clone(), fades: self.fades.clone(), strips: RefCell::default() })
    }
}

struct Ghost {
    label: SharedString,
    p: Palette,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(px(4.))
            .border_1()
            .border_color(self.p.accent)
            .bg(self.p.bg)
            .opacity(0.85)
            .font_family(self.p.ui_font)
            .text_size(px(12.))
            .text_color(self.p.fg)
            .child(self.label.clone())
    }
}

struct Groups {
    palette: Rc<Cell<Palette>>,
    zen: Rc<Cell<bool>>,
    ws: WeakEntity<Workspace>,
    motion: TabMotion,
    bounds: PaneBounds,
    dimmed: Dimmed,
    fades: ScrimFades,
    /// One scroller per tab group, by node: the strip's offset and which tab it last scrolled to.
    strips: RefCell<HashMap<u64, Strip>>,
}

#[derive(Clone, Default)]
struct Strip {
    scroll: ScrollHandle,
    revealed: Rc<Cell<Option<(PanelId, i32)>>>,
}

/// What the last painted layout says about the strip: (scroll, content, view).
fn strip_numbers(scroll: &ScrollHandle) -> (f32, f32, f32) {
    let view = f32::from(scroll.bounds().size.width);
    let content = view + f32::from(scroll.max_offset().x).max(0.);
    (-f32::from(scroll.offset().x), content, view)
}

impl TabGroupRenderer for Groups {
    fn frame(&self, group: &TabGroupContext, _: &mut Window, _: &mut App) -> Stateful<Div> {
        let slot = self.bounds.borrow_mut().entry(group.node().as_u64()).or_default().clone();
        let record = canvas(move |bounds, _, _| slot.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        div().id("tab-group").relative().bg(self.palette.get().bg).child(record)
    }

    fn render_tab_bar(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> AnyElement {
        if self.zen.get() {
            return div().into_any_element();
        }
        let p = self.palette.get();
        let focused = group.active_panel().is_some_and(|a| a.focus_handle(cx).contains_focused(window, cx));
        let active_id = group.active_panel().map(|a| a.panel_id(cx));
        let draggable = group.is_draggable();
        let droppable = group.is_droppable();
        let closable = group.is_closable();
        let count = group.panels().len();

        let strip = self.strips.borrow_mut().entry(group.node().as_u64()).or_default().clone();
        let (scroll, content, view) = strip_numbers(&strip.scroll);
        // The cap comes from the pane, not from the strip: the strip is only as wide as its tabs, so capping a
        // tab by it would hold a lone short tab at the width it happened to have (the agenda's "…").
        let pane_w = self.bounds.borrow().get(&group.node().as_u64()).map_or(0., |b| f32::from(b.get().size.width));
        let max_w = tab_strip::tab_max_width(pane_w);
        let current_view = window.current_view();
        let node_key = group.node().as_u64();
        let leaving = self.motion.leaving(node_key, cx);
        // Where each live tab sits among the strip's children, which include the ghosts.
        let mut order: Vec<bool> = group.panels().iter().filter(|a| a.visible(cx)).map(|_| true).collect();
        for g in &leaving {
            order.insert(g.pos.min(order.len()), false);
        }
        let child_of: Vec<usize> = order.iter().enumerate().filter(|(_, live)| **live).map(|(i, _)| i).collect();
        let mut animating = !leaving.is_empty();
        let visible: Vec<_> = group.panels().iter().enumerate().filter(|(_, pn)| pn.visible(cx)).collect();
        let mut tabs: Vec<AnyElement> = visible
            .into_iter()
            .enumerate()
            .map(|(pos, (ix, panel))| {
                let id = panel.panel_id(cx);
                let active = Some(id) == active_id;
                let label: SharedString = PanelHandle::of(panel).and_then(|h| h.tab_name(cx)).unwrap_or_default();
                let style = self.ws.upgrade().and_then(|w| w.read(cx).tab_style_of_panel(id, cx));
                // The dirty dot is drawn apart from the name, so that it alone can fade.
                let (name, dirty): (SharedString, bool) = match label.strip_suffix(DIRTY) {
                    Some(name) => (name.to_string().into(), true),
                    None => (label.clone(), false),
                };
                let dot = self.motion.dot_alpha(id, dirty, cx);
                let opening = self.motion.opening(id, cx);
                animating |= opening.is_some() || dot != if dirty { 1. } else { 0. };
                let child = child_of.get(pos).copied().unwrap_or(pos);
                let mut tab = div()
                    .id(("tab", ix))
                    .flex()
                    .items_center()
                    .gap_2()
                    .h_full()
                    .flex_shrink_0()
                    .max_w(px(max_w))
                    .pl_3()
                    .pr_1()
                    .cursor_pointer()
                    .font_family(p.ui_font)
                    .text_size(px(12.))
                    .text_color(if active { p.fg } else { p.muted })
                    // Room for the group's one underline, painted over the strip.
                    .border_b_2()
                    .border_color(p.bg.opacity(0.0))
                    .hover(move |s| s.text_color(p.fg))
                    .on_click({
                        let g = group.clone();
                        let scroll = strip.scroll.clone();
                        move |_, w, cx| {
                            // A click on a half-clipped tab shows it whole, even when it is already the active one.
                            scroll.scroll_to_item(child);
                            g.select_tab(ix, w, cx);
                            cx.notify(current_view);
                        }
                    })
                    .children(style.map(|s| crate::sidebar::glyph(&s, false, 12., &p)))
                    .child({
                        // A new tab's name widens from nothing and fades in.
                        let name_el = div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name);
                        match opening {
                            Some((grow, alpha)) => name_el.opacity(alpha).when_some(grow, |d, g| d.max_w(px(max_w * g))),
                            None => name_el,
                        }
                    })
                    .when(dot > 0., |d| d.child(div().flex_shrink_0().opacity(dot).child("\u{2022}")))
                    .child(
                        div()
                            .id(("tab-close", ix))
                            .debug_selector(move || format!("tab-close-{ix}"))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .size(px(16.))
                            .rounded(px(3.))
                            .text_color(p.muted)
                            .when(!closable, |d| d.opacity(0.0))
                            .hover(move |s| s.bg(p.border).text_color(p.fg))
                            .on_click({
                                let ws = self.ws.clone();
                                move |_, w, cx| {
                                    cx.stop_propagation();
                                    // Through `close_checked`: a dirty file is saved or asked about first.
                                    ws.update(cx, |ws, cx| ws.close_panel_by_id(id, w, cx)).ok();
                                }
                            })
                            .child(gpui_kit::component::Icon::new(gpui_kit::component::IconName::Close).size(px(10.))),
                    );
                if draggable {
                    if let Some(drag) = group.drag_panel(ix, cx) {
                        tab = tab.on_drag(drag, move |drag, offset, _, cx| {
                            cx.stop_propagation();
                            drag.set_drag_offset(offset);
                            drag.set_preview_size(size(px(96.), px(30.)));
                            let label = label.clone();
                            cx.new(|_| Ghost { label, p })
                        });
                    }
                }
                if droppable {
                    tab = tab.drag_over::<DragPanel>(move |s, _, _, _| s.bg(p.border)).on_drop({
                        let g = group.clone();
                        move |drag: &DragPanel, w, cx| g.drop_panel(drag.clone(), Some(ix), true, w, cx)
                    });
                }
                tab.into_any_element()
            })
            .collect();
        for g in leaving {
            let at = g.pos.min(tabs.len());
            tabs.insert(at, ghost_tab(g, max_w, p));
        }

        let active_pos =
            group.panels().iter().filter(|a| a.visible(cx)).position(|a| Some(a.panel_id(cx)) == active_id);
        // A new active tab is scrolled whole into view, by our own arithmetic against the layout as painted. The
        // reveal repeats frame by frame until it has nothing left to move, and only then counts as done; it is
        // keyed on the active tab and the strip's width, so a hand-scrolled strip at the same width stays put.
        let key = tab_strip::reveal_key(active_id, view);
        let active_child = active_pos.and_then(|pos| child_of.get(pos).copied());
        if let Some(pos) = active_child.filter(|_| tab_strip::needs_reveal(&strip.revealed.get(), &key)) {
            let sc = &strip.scroll;
            match sc.bounds_for_item(pos).filter(|_| view > 0.) {
                Some(b) => {
                    let left = f32::from(sc.bounds().origin.x);
                    let (lo, hi) = (f32::from(b.left()) - left, f32::from(b.right()) - left);
                    let to = tab_strip::reveal_scroll(lo, hi, scroll, content, view);
                    if (to - scroll).abs() < 0.5 {
                        // A tab still widening is not yet revealed.
                        if !animating {
                            strip.revealed.set(key);
                        }
                    } else {
                        sc.set_offset(point(px(-to), sc.offset().y));
                        window.on_next_frame(move |_, cx| cx.notify(current_view));
                    }
                }
                None => window.on_next_frame(move |_, cx| cx.notify(current_view)),
            }
        }

        let arrows = tab_strip::arrows(scroll, content, view);
        let arrow = |id: &'static str, dir: tab_strip::Dir, enabled: bool| {
            let icon = match dir {
                tab_strip::Dir::Left => gpui_kit::component::IconName::ChevronLeft,
                tab_strip::Dir::Right => gpui_kit::component::IconName::ChevronRight,
            };
            let sc = strip.scroll.clone();
            div()
                .id(id)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(22.))
                .text_color(p.muted)
                .when(!enabled, |d| d.opacity(0.35))
                .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(p.border).text_color(p.fg)))
                .on_click(move |_, _, cx| {
                    let (scroll, content, view) = strip_numbers(&sc);
                    let left = f32::from(sc.bounds().origin.x);
                    let tabs: Vec<(f32, f32)> = (0..sc.children_count())
                        .filter_map(|i| sc.bounds_for_item(i))
                        .map(|b| (f32::from(b.left()) - left + scroll, f32::from(b.right()) - left + scroll))
                        .collect();
                    let to = tab_strip::arrow_target(&tabs, scroll, view, content, dir);
                    sc.set_offset(point(px(-to), sc.offset().y));
                    cx.notify(current_view);
                })
                .child(gpui_kit::component::Icon::new(icon).size(px(12.)))
        };

        // The layout this frame paints may change what the strip needs (a resize, a tab opened): if so, once more.
        let sample = (arrows, view.round() as i32);
        let probe = strip.scroll.clone();
        window.on_next_frame(move |_, cx| {
            let (s, c, v) = strip_numbers(&probe);
            if (tab_strip::arrows(s, c, v), v.round() as i32) != sample {
                cx.notify(current_view);
            }
        });

        if animating {
            window.request_animation_frame();
        }

        // The one underline: painted after the strip's layout, so it reads this frame's tab bounds.
        let line = active_id.zip(active_child).map(|(id, child)| {
            let (motion, sc) = (self.motion.clone(), strip.scroll.clone());
            let name = group.active_panel().and_then(|a| PanelHandle::of(a).and_then(|h| h.tab_name(cx))).unwrap_or_default();
            canvas(
                |_, _, _| (),
                move |_, _, window, cx| {
                    let Some(b) = sc.bounds_for_item(child) else { return };
                    let view = sc.bounds();
                    let target = (f32::from(b.left() - view.left()), f32::from(b.size.width));
                    let name = name.strip_suffix(DIRTY).unwrap_or(&name);
                    let ((x, w), gliding) = motion.underline(node_key, id, name, target, cx);
                    if gliding {
                        window.request_animation_frame();
                    }
                    if focused {
                        let at = point(view.left() + sc.offset().x + px(x), view.bottom() - px(2.));
                        let quad = fill(Bounds::new(at, size(px(w), px(2.))), p.accent);
                        window.with_content_mask(Some(ContentMask { bounds: view }), |window| window.paint_quad(quad));
                    }
                },
            )
            .absolute()
            .size_full()
        });

        let node = group.node();
        let mut rest = div().id("tab-bar-rest").h_full().flex_1().min_w_8();
        if droppable {
            rest = rest.drag_over::<DragPanel>(move |s, _, _, _| s.bg(p.border)).on_drop({
                let g = group.clone();
                move |drag: &DragPanel, w, cx| {
                    let ix = (drag.source() == node).then(|| count.saturating_sub(1));
                    g.drop_panel(drag.clone(), ix, false, w, cx)
                }
            });
        }

        div()
            .debug_selector(|| "tab-bar".to_string())
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .h(px(TAB_BAR_H))
            // Neutral across the bar: only the active tab's underline is the accent (user, 2026-11-30).
            .border_b_1()
            .border_color(p.border)
            .when(arrows.show, |d| d.child(arrow("tab-scroll-left", tab_strip::Dir::Left, arrows.left)))
            .child(
                div()
                    .relative()
                    .flex()
                    .min_w_0()
                    .h_full()
                    .child(
                        div()
                            .id("tab-strip")
                            .flex()
                            .flex_row()
                            .min_w_0()
                            .h_full()
                            .overflow_x_scroll()
                            .track_scroll(&strip.scroll)
                            .children(tabs),
                    )
                    .children(line),
            )
            .when(arrows.show, |d| d.child(arrow("tab-scroll-right", tab_strip::Dir::Right, arrows.right)))
            .child(rest)
            .into_any_element()
    }

    fn render_active_panel(&self, panel: AnyView, group: &TabGroupContext, _: &mut Window, cx: &mut App) -> AnyElement {
        let node = group.node().as_u64();
        let fade = self.fades.borrow().get(&node).copied();
        div()
            .id("tab-content")
            .flex_1()
            .relative()
            .overflow_hidden()
            .child(panel.cached(StyleRefinement::default().absolute().size_full()))
            .children(pane_motion::scrim(node, self.dimmed.borrow().contains(&node), fade, self.palette.get().bg, cx))
            .into_any_element()
    }

    fn render_drop_indicator(&self, indicator: DropIndicator, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let p = self.palette.get();
        let to = indicator.to();
        Some(
            div()
                .absolute()
                .left(to.origin().x)
                .top(to.origin().y)
                .w(to.size().width)
                .h(to.size().height)
                .bg(p.accent.opacity(0.14))
                .border_1()
                .border_color(p.accent.opacity(0.6))
                .into_any_element(),
        )
    }
}

/// A closed tab on its way out: shrinking and fading, with nothing to click.
fn ghost_tab(g: Leaving, max_w: f32, p: Palette) -> AnyElement {
    div()
        .flex_shrink_0()
        .h_full()
        .overflow_hidden()
        .opacity(1. - g.gone)
        .when(g.shrink, |d| d.max_w(px(max_w * (1. - g.gone))))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .h_full()
                .max_w(px(max_w))
                .pl_3()
                .pr_1()
                .whitespace_nowrap()
                .font_family(p.ui_font)
                .text_size(px(12.))
                .text_color(p.muted)
                .children(g.style.map(|s| crate::sidebar::glyph(&s, false, 12., &p)))
                .child(g.label)
                .child(div().flex_shrink_0().size(px(16.))),
        )
        .into_any_element()
}

/// Which side a split lands on.
pub const SPLIT_RIGHT: Placement = Placement::Right;
