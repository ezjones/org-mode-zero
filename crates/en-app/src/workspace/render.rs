//! Workspace root view and chrome layout (`Render for Workspace`).
use super::{
    Back, ClearFilter, CloseTab, Forward, LeaveZen, NextTab, OpenFile, OpenFolder, PrevTab,
    ResizeHandle, ToggleMarkup, ToggleProperties, ToggleStats, ToggleZen, Workspace,
};
use crate::bar_motion::Slot;
use crate::settings::SidebarView;
use crate::sidebar::{self, RowCtx};
use crate::sidebar_rows::RowKind;
use crate::theme;
use crate::zen;
use en_ext::Preset;
use gpui_kit::*;

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette.get();
        self.palette.set(p);
        self.tick(window, cx);
        self.capture_forget_drawn();
        let cards = self.settings.sidebar_view == SidebarView::Cards;
        // A hidden sidebar keeps no focus, even while it is still sliding out.
        if !self.settings.sidebar_visible && self.filter_input.read(cx).focus_handle(cx).is_focused(window) {
            match &self.editor {
                Some(ed) => ed.read(cx).focus_handle().clone().focus(window, cx),
                None => self.focus.focus(window, cx),
            }
        }
        let (mark_out, mark_in) = (self.drag_mark_fading(), self.drag_mark_fades().0);
        let now = self.anim.now_ms(cx);
        let active = self.active_rel(cx);
        let active_title = active.clone();
        let colors = theme::keyword_colors(&self.settings.todo_faces);
        let row_colors = colors.clone();
        let drag_row = self.sidebar_drag_row();
        let drag_mark = self.sidebar_mark();
        let rows_len = self.rows.len();
        let filter_on = self.filter(cx).is_active();
        let sidebar = if self.rows.is_empty() {
            let text = if self.index.is_some() && self.filter(cx).is_active() { "Nothing matches".to_string() } else { self.index_status.clone() };
            sidebar::empty(text, p).into_any_element()
        } else {
            list(
                self.list.clone(),
                cx.processor(move |this: &mut Workspace, ix: usize, _, cx| {
                    let row = this.rows[ix].clone();
                    let current = matches!(&row.kind, RowKind::File { rel } if active.as_ref() == Some(rel));
                    let chevron = this.anim.tweens.get(&row.key).map(|t| t.value(now)).unwrap_or(if row.open { 1. } else { 0. });
                    let draggable = !filter_on && matches!(row.kind, RowKind::Heading { .. } | RowKind::File { .. });
                    let (into, line) = sidebar::mark_for(&drag_mark, ix, rows_len);
                    let c = RowCtx {
                        colors: row_colors.clone(),
                        p,
                        selected: this.selected == Some(ix),
                        current,
                        chevron,
                        factor: this.anim.factor(ix),
                        draggable,
                        lifted: drag_row == Some(ix),
                        into,
                        line,
                        mark_in,
                        mark_out: mark_out.as_ref().and_then(|(mark, key)| {
                            let (into, line) = sidebar::mark_for(mark, ix, rows_len);
                            (into || line.is_some()).then_some((into, line, *key))
                        }),
                    };
                    let el = sidebar::row_el(ix, &row, c, cx);
                    this.capture_row(&row.key, el, p, cx)
                }),
            )
            .size_full()
            .into_any_element()
        };
        let zen = self.zen;
        let slide = self.sidebar_slide(cx);
        self.ensure_menu_popup(window, cx);
        let menu_bar = ((!zen && self.settings.show_menu_bar) || self.menu.is_some()).then(|| {
            let popup = self.menu_popup.as_ref().map(|(e, _)| e.clone());
            crate::menu_bar::bar(self.menu, popup, p, cx)
        });
        let title: String = active_title
            .as_ref()
            .and_then(|r| r.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Org Mode Zero".to_string());
        let toggle = {
            let ws = cx.entity();
            crate::title_bar::sidebar_toggle(self.settings.sidebar_visible, self.sidebar_toggle_tip(), &self.sidebar_btn_focus, p, move |window, cx| {
                ws.update(cx, |w, cx| {
                    let _ = w.run_command("app::toggle_sidebar", window, cx);
                });
            })
        };
        let room = crate::title_bar::Room::of(window);
        let preview = self.toolbar(room, p, cx);
        let search = || {
            let ws = cx.entity();
            let key = en_ext::key_label(self.settings.preset, "search::text");
            Some(crate::title_bar::Search {
                tip: match &key {
                    Some(k) => format!("Search every file ({k})").into(),
                    None => "Search every file".into(),
                },
                key: key.map(Into::into),
                on_click: Box::new(move |window, cx| {
                    ws.update(cx, |w, cx| {
                        let _ = w.run_command("search::text", window, cx);
                    });
                }),
            })
        };
        let with_toggle = |rest: AnyElement| div().h_full().flex_none().flex().items_center().child(toggle).child(rest).into_any_element();
        let (top_bar, menu_bar_strip) = match menu_bar {
            Some(b) if zen => (None, Some(div().absolute().top_0().left_0().right_0().child(crate::menu_bar::strip(b, p)))),
            Some(b) => (Some(crate::title_bar::render(title, with_toggle(b.into_any_element()), preview, search(), room, p)), None),
            None if zen => (None, None),
            None => (Some(crate::title_bar::render(title, with_toggle(div().into_any_element()), preview, search(), room, p)), None),
        };
        let panel = (self.settings.panel_open && !zen).then(|| {
            let lines = self.properties_lines(cx);
            div()
                .debug_selector(|| "properties-panel".to_string())
                .w(px(240.))
                .h_full()
                .flex_none()
                .border_l_1()
                .border_color(p.border)
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .children(lines.into_iter().enumerate().map(|(i, l)| {
                    let row = div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis();
                    if i == 0 { row.text_color(p.muted).child(l) } else { row.child(l) }
                }))
                .children(self.stats_section(cx).map(|s| crate::stats_view::section(s, &p)))
        });
        let main = div().relative().flex_1().min_h_0().child(self.dock.clone()).children(self.pane_cover_layer(cx)).children(self.capture_scrim(cx));
        self.bar_motion_sync(window, cx);
        let echo = self.toast(cx);
        let tag = self.settings.preset.tag();
        let root = div()
            .key_context("Workspace")
            .relative()
            .track_focus(&self.focus)
            .on_modifiers_changed(cx.listener(|w, e: &ModifiersChangedEvent, window, cx| {
                let m = e.modifiers;
                if w.settings.preset == Preset::Windows
                    && w.alt_tap.modifiers(m.alt, m.control || m.shift || m.platform || m.function)
                {
                    w.open_menu(Some(en_ext::Menu::File), window, cx);
                }
            }))
            .on_action(cx.listener(|w, _: &ToggleProperties, _, cx| w.toggle_properties(cx)))
            .on_action(cx.listener(|w, _: &ToggleStats, _, cx| w.toggle_stats(cx)))
            .on_action(cx.listener(|w, _: &ToggleZen, window, cx| w.toggle_zen(window, cx)))
            .on_action(cx.listener(|w, _: &LeaveZen, window, cx| w.leave_zen(window, cx)))
            .on_action(cx.listener(|w, _: &ToggleMarkup, _, cx| w.toggle_markup(cx)))
            .on_action(cx.listener(|w, _: &en_editor::actions::Find, window, cx| w.open_find(true, window, cx)))
            .on_action(cx.listener(|w, _: &en_editor::actions::FindBackward, window, cx| w.open_find(false, window, cx)))
            .on_action(cx.listener(|w, _: &CloseTab, window, cx| w.close_tab(window, cx)))
            .on_action(cx.listener(|w, _: &NextTab, window, cx| w.next_tab(window, cx)))
            .on_action(cx.listener(|w, _: &PrevTab, window, cx| w.prev_tab(window, cx)))
            .on_action(cx.listener(|w, _: &OpenFile, window, cx| w.prompt_open_file(window, cx)))
            .on_action(cx.listener(|w, _: &OpenFolder, _, cx| w.prompt_open_folder(cx)))
            .on_action(cx.listener(|w, _: &Back, window, cx| w.go_back(window, cx)))
            .on_action(cx.listener(|w, _: &Forward, window, cx| w.go_forward(window, cx)))
            .capture_action(cx.listener(|w, _: &en_editor::actions::KeyboardQuit, window, cx| w.export_quit(window, cx)))
            .capture_key_down(cx.listener(|w, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" && (w.cancel_resize(cx) | w.sidebar_drag_escape(cx) | w.pane_drag_escape(window, cx)) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|w, e: &MouseMoveEvent, _, cx| w.resize_move(f32::from(e.position.x), cx)))
            .on_drag_move(cx.listener(|w, e: &DragMoveEvent<sidebar::SidebarDrag>, _, cx| w.sidebar_drag_pointer(e.event.position, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|w, _: &MouseUpEvent, _, cx| {
                    w.resize_up(cx);
                    // A release the rows' own drop did not take (over nothing): the marks go.
                    w.sidebar_drag_cancel(cx);
                    // A heading row's drop stops the release before it gets here.
                    w.pane_drag_cancel(cx);
                }),
            )
            .on_action(cx.listener(|w, _: &ClearFilter, window, cx| w.clear_filter(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(p.ui_font)
            .children(top_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children((!zen && (self.settings.sidebar_visible || slide.is_some())).then(|| {
                        let mut side = div()
                            .debug_selector({
                                let shown = self.settings.sidebar_visible;
                                move || if shown { "sidebar".to_string() } else { "sidebar-hidden".to_string() }
                            })
                            .w(px(self.side_width()))
                            .h_full()
                            .flex_none()
                            .relative()
                            .border_r_1()
                            .border_color(p.border)
                            .flex()
                            .flex_col()
                            .child(self.capture_sidebar_probe())
                            .child(sidebar::header(p, self.can_go_back(), self.can_go_forward(), self.settings.sidebar_counts, cards, cx));
                        side = if cards {
                            side.child(sidebar::filter_box(&self.filter_input)).child(crate::cards_view::columns(self, p, cx))
                        } else {
                            side.child(sidebar::filter_box(&self.filter_input))
                                .child(sidebar::chip_row(&self.chip_list, &self.chips_on, p, &colors, cx))
                                .child(sidebar::list_area(sidebar, &self.sidebar_scroll(), cx))
                                .child(crate::cards_view::resize_handle("sidebar-resize", ResizeHandle::Sidebar, cx))
                        };
                        crate::sidebar_motion::slid(side, slide, self.settings.sidebar_visible, window)
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .children(self.lossy_bar.clone().map(|b| {
                                let bar = div().px_3().py_1().bg(p.org.priority.bg).text_color(p.org.priority.fg).child(b);
                                self.bar_entering(Slot::Lossy, bar, cx)
                            }))
                            .children(self.bar_ghost(Slot::Lossy, p, cx))
                            .children(self.file_bar(cx).map(|b| {
                                let bar = crate::file_bar::bar_el(b, p, cx);
                                self.bar_entering(Slot::File, bar, cx)
                            }))
                            .children(self.bar_ghost(Slot::File, p, cx))
                            .children(self.export_bar_el(p, cx))
                            .child(main)
                            .children(self.capture_panel(p, cx))
                            .children(self.bar_ghost(Slot::Find, p, cx))
                            .children(self.find.clone().map(|f| self.bar_entering(Slot::Find, div().w_full().flex_none().child(f), cx)))
                            .children(self.todo_select.clone()),
                    )
                    .children(panel),
            )
            .children(self.wk.hints.as_deref().map(|h| crate::which_key::panel(h, p)))
            .child({
                // One footer row: the echo area (messages) with the status at its right end. The minibuffer takes
                // the echo area's place while it is open.
                let clock_badge = (!zen).then(|| self.active_clock_label(cx)).flatten().map(|label| {
                    div()
                        .debug_selector(|| "clock-status".to_string())
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(p.accent)
                        .whitespace_nowrap()
                        .child(label)
                });
                let status = (!zen).then(|| {
                    div()
                        .debug_selector(|| "status-line".to_string())
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .whitespace_nowrap()
                        .child(self.status().to_string())
                });
                match self.minibuffer().cloned().or_else(|| self.closing_mb.clone()) {
                    Some(mb) => div()
                        .w_full()
                        .flex_none()
                        .border_t_1()
                        .border_color(p.border)
                        .child(mb)
                        .children(status.map(|s| {
                            div()
                                .px_3()
                                .py(px(3.))
                                .border_t_1()
                                .border_color(p.border)
                                .flex()
                                .items_center()
                                .gap_3()
                                .children(clock_badge)
                                .child(s)
                        }))
                        .into_any_element(),
                    None => div()
                        .w_full()
                        .flex_none()
                        .h(px(26.))
                        .px_3()
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .debug_selector(|| "echo-area".to_string())
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.5))
                                .text_color(p.fg)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .children(echo),
                        )
                        .children(clock_badge)
                        .children(status)
                        .into_any_element(),
                }
            })
            .children(zen.then(|| {
                div()
                    .id("fade-toggle")
                    .debug_selector(|| "fade-toggle".to_string())
                    .absolute()
                    .right_3()
                    .bottom_3()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(if self.settings.fade { p.accent } else { p.muted })
                    .hover(move |s| s.bg(p.border))
                    .on_mouse_down(MouseButton::Left, cx.listener(|w, _: &MouseDownEvent, _, cx| w.toggle_fade(cx)))
                    .child(self.fade_toggle_label())
            }))
            .children(menu_bar_strip)
            .children(self.row_menu.as_ref().map(|m| {
                deferred(
                    anchored()
                        .position(m.pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(div().debug_selector(|| "row-menu".to_string()).occlude().child(m.popup.clone())),
                )
            }))
            .children(self.style_picker.as_ref().map(|(p, _, pos)| {
                deferred(anchored().position(*pos).anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.)).child(p.clone()))
            }))
            .children(self.capture_flight_el(p, cx))
            .children(self.drag_ghost_el(p, window, cx))
            .children(self.search.clone())
            .children(self.link_card_el(p))
            .children((zen && self.zen_hint).then(|| {
                div()
                    .debug_selector(|| "zen-hint".to_string())
                    .absolute()
                    .bottom_6()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(zen::HINT_TEXT)
            }));
        div().key_context(tag).size_full().child(crate::commands::register(root, cx))
    }
}
