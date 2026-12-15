//! The top bar's fixed toolbar (#420): Capture, Agenda with the overdue badge, the Preview split button and its
//! format menu, then Split right, Outline pane, Zen and Settings. Every button runs its command through
//! `Workspace::run_command`; tips (the kit's) take the active preset's key from `en_ext::key_label`. Zen hides it.
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    separator::Separator,
    Disableable as _, Icon, IconName,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use org_index::{build_agenda, AgendaSpec, FileSet, RowKind, Span};

const H: f32 = 32.;
const R: f32 = 8.;
/// The chevron's width.
const CHEVRON_W: f32 = 30.;

/// The Preview menu: label, test id, command.
const EXPORTS: [(&str, &str, &str); 5] = [
    ("PDF", "pdf", "app::export_pdf"),
    ("Word", "docx", "app::export_docx"),
    ("EPUB", "epub", "app::export_epub"),
    ("HTML", "html", "app::export_html"),
    ("Markdown", "md", "app::export_markdown"),
];

impl Workspace {
    /// Overdue rows of today's agenda, cached per agenda snapshot and day.
    pub fn toolbar_overdue(&self) -> usize {
        let s = self.now();
        let today = org_core::Date { year: s.year, month: s.month, day: s.day };
        let stamp = (std::sync::Arc::as_ptr(&self.agenda.files) as usize, today);
        if let Some((k, n)) = self.overdue_cache.get() {
            if k == stamp {
                return n;
            }
        }
        let spec = AgendaSpec {
            start: today,
            span: Span::Day,
            warning_days: crate::agenda_view::WARNING_DAYS,
            week_start: 0,
            plain_stamps: self.settings.agenda_plain_timestamps,
            grid: None,
        };
        let files = FileSet {
            include: self.settings.agenda_files.iter().map(Into::into).collect(),
            exclude: self.settings.agenda_exclude.iter().map(Into::into).collect(),
        };
        let n = build_agenda(&self.agenda, &files, &spec, today, (s.hour, s.minute))
            .iter()
            .flat_map(|d| &d.rows)
            .filter(|r| r.kind == RowKind::Overdue)
            .count();
        self.overdue_cache.set(Some((stamp, n)));
        n
    }

    fn tip_of(&self, what: &str, id: &str) -> SharedString {
        match en_ext::key_label(self.settings.preset, id) {
            Some(k) => format!("{what} ({k})").into(),
            None => what.to_string().into(),
        }
    }

    /// The toolbar, or `None` in zen. Without full `room` the buttons are their icons alone.
    pub(crate) fn toolbar(&self, room: crate::title_bar::Room, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.zen() {
            return None;
        }
        let words = room == crate::title_bar::Room::Full;
        let (usable, open) = self.preview_button_state(cx);
        let overdue = self.toolbar_overdue();
        // The badge pops when its number changes, never for the first number it shows.
        let pop = match self.overdue_drawn.get() {
            None => false,
            Some((n, popped)) => popped || n != overdue,
        };
        self.overdue_drawn.set(Some((overdue, pop)));
        let menu_open = self.toolbar_menu && usable;
        let ws = cx.entity();
        let run = move |id: &'static str| {
            let ws = ws.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                ws.update(cx, |w, cx| {
                    w.toolbar_menu = false;
                    w.run_command(id, window, cx).ok();
                    cx.notify();
                })
            }
        };
        let hover = p.border;
        // The kit button at the mockup's size. Not a tab stop (the old controls were none), and it still occludes
        // so a press never drags the title bar. A kit button keeps a press from moving focus, as these did.
        let button = |sel: &'static str| {
            Button::new(sel)
                .debug_selector(move || sel.to_string())
                .tab_stop(false)
                .occlude()
                .h(px(H))
                .rounded(px(R))
                .cursor_pointer()
        };
        let word = |sel: &'static str, id: &'static str, icon: IconName, label: &'static str, cmd: &'static str, tip_text: SharedString| {
            let badge = (id == "agenda" && overdue > 0).then(|| {
                let draw = move |k: f32| {
                    div().debug_selector(|| "toolbar-agenda-badge".to_string()).child(
                        // The kit tag's 1 px border is part of the mockup's 17 px line and 6 px padding.
                        crate::agenda_day::tag(p.bg, p.org.priority.fg)
                            .min_w(px(17. * k))
                            .justify_center()
                            .px(px(5. * k))
                            .py(px(0.))
                            .rounded(px(999.))
                            .text_size(px(11. * k))
                            .line_height(px(15. * k))
                            .font_weight(FontWeight::BOLD)
                            .child(overdue.to_string()),
                    )
                };
                if pop {
                    crate::motion::fx::badge_pop(("toolbar-agenda-badge-fx", overdue), cx, draw)
                } else {
                    draw(1.0).into_any_element()
                }
            });
            button(sel)
                .outline()
                .px(px(if words { 12. } else { 8. }))
                .bg(p.bg)
                .border_color(p.border)
                .text_color(p.fg)
                .accessibility_label(label)
                .tooltip(tip_text)
                .on_click(run(cmd))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(Icon::new(icon).size(px(15.)))
                        .children(words.then_some(label))
                        .children(badge),
                )
        };
        let icon_btn = |sel: &'static str, icon: Icon, cmd: &'static str, what: &'static str, on: bool| {
            button(sel)
                .ghost()
                .w(px(H))
                .px(px(0.))
                .text_color(if on { p.accent } else { p.muted })
                .accessibility_label(what)
                .tooltip(self.tip_of(what, cmd))
                .on_click(run(cmd))
                .child(icon.size(px(17.)))
        };
        let preview = crate::title_bar::preview_button(usable, open, words, self.preview_button_tip(), p, {
            let ws = cx.entity();
            move |window, cx| {
                ws.update(cx, |w, cx| {
                    w.toolbar_menu = false;
                    w.preview_button_click(window, cx)
                })
            }
        });
        let chevron = {
            let ws = cx.entity();
            button("toolbar-preview-menu")
                .ghost()
                .w(px(CHEVRON_W))
                .px(px(0.))
                .rounded_tl(px(0.))
                .rounded_bl(px(0.))
                .text_color(p.muted)
                .accessibility_label("Export formats")
                .disabled(!usable)
                .when(!usable, |b| b.opacity(0.4))
                .on_click(move |_, _, cx| {
                    ws.update(cx, |w, cx| {
                        w.toolbar_menu = !w.toolbar_menu;
                        cx.notify();
                    })
                })
                .child(Icon::new(IconName::ChevronDown).size(px(14.)))
        };
        let item = |sel: String, label: String, cmd: &'static str, then: Option<&'static str>| {
            let ws = cx.entity();
            div()
                .id(SharedString::from(sel.clone()))
                .debug_selector(move || sel.clone())
                .px_3()
                .py_1()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(label)
                .on_click(move |_, window, cx| {
                    ws.update(cx, |w, cx| {
                        w.toolbar_menu = false;
                        w.run_command(cmd, window, cx).ok();
                        if let Some(t) = then {
                            w.run_command(t, window, cx).ok();
                        }
                        cx.notify();
                    })
                })
        };
        let list = menu_open.then(|| {
            let mut col = div().occlude().flex().flex_col().p_1().min_w(px(180.)).bg(p.bg).text_color(p.fg).text_size(px(13.)).border_1().border_color(p.border).rounded(px(R));
            for (label, ext, cmd) in EXPORTS {
                col = col.child(item(format!("toolbar-menu-{ext}"), label.to_string(), cmd, None));
            }
            col = col
                .child(Separator::horizontal().my_1().color(p.border))
                .child(item("toolbar-menu-reader".into(), "Open the reader".into(), "app::export_preview", None))
                .child(item("toolbar-menu-template".into(), "Choose template\u{2026}".into(), "app::export_preview", Some("preview::template_pick")));
            div().absolute().top_full().right_0().child(deferred(anchored().anchor(Anchor::TopRight).snap_to_window_with_margin(px(8.)).child(div().mt_1().child(col))))
        });
        Some(
            div()
                .debug_selector(|| "toolbar".to_string())
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(if room == crate::title_bar::Room::Tight { 2. } else { 6. }))
                .mr_1()
                .child(word("toolbar-capture", "capture", IconName::Plus, "Capture", "app::capture", self.tip_of("Capture", "app::capture")))
                .child(word("toolbar-agenda", "agenda", IconName::Calendar, "Agenda", "app::agenda", self.tip_of("Agenda", "app::agenda")))
                .child(div().relative().flex_none().flex().items_center().child(preview).child(chevron).children(list))
                .child(Separator::vertical().h(px(22.)).mx_1().color(p.border))
                .child(icon_btn("toolbar-split", Icon::new(gpui_kit::assets::IconName::Columns2), "pane::split_right", "Split the pane", false))
                .child(icon_btn("toolbar-outline", Icon::new(gpui_kit::assets::IconName::ListTree), "pane::outline", "Outline", self.outline_pane(cx).is_some()))
                .child(icon_btn("toolbar-zen", Icon::new(IconName::Maximize), "app::toggle_zen", "Zen: only the text", false))
                .child(icon_btn("toolbar-settings", Icon::new(IconName::Settings), "app::settings", "Settings", self.settings_active(cx)))
                .into_any_element(),
        )
    }
}
