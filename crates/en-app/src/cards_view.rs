//! The two columns of the cards view: the library, and the selected place's cards. What is listed is
//! `library` (pure).
use crate::library::{Card, LibRow, Place};
use crate::sidebar_rows::display_label;
use crate::sidebar::ROW_H;
use crate::theme::Palette;
use crate::workspace::{ResizeHandle, Workspace};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;

/// The grab strip on a column's right edge.
pub(crate) fn resize_handle(id: &'static str, which: ResizeHandle, cx: &mut Context<Workspace>) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .absolute()
        .top_0()
        .right_0()
        .h_full()
        .w(px(6.))
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |w, e: &MouseDownEvent, _, cx| {
                w.resize_down(which, f32::from(e.position.x), e.click_count, cx);
                cx.stop_propagation();
            }),
        )
}

/// One library row: chevron, icon, name; the selected place is a rounded pill inset from the column's edges.
fn library_row(ix: usize, row: &LibRow, selected: bool, p: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let chevron: AnyElement = if row.has_children {
        let angle = crate::motion::fx::chevron_angle(if row.open { 1. } else { 0. });
        div()
            .id(("library-chevron", ix))
            .debug_selector(move || format!("library-chevron-{ix}"))
            .w(px(14.))
            .h(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.muted)
            .child(Icon::new(IconName::ChevronRight).size(px(11.)).rotate(Radians(angle)))
            .on_click(cx.listener(move |w, _, _, cx| {
                cx.stop_propagation();
                w.toggle_library_folder(ix, cx);
            }))
            .into_any_element()
    } else {
        div().w(px(14.)).flex_none().into_any_element()
    };
    let plain = |icon: IconName| Icon::new(icon).size(px(13.)).text_color(p.muted).flex_none().into_any_element();
    let icon = match (&row.place, row.style) {
        (Place::All, _) => plain(IconName::Inbox),
        (Place::Recent, _) => plain(IconName::Calendar),
        (Place::Folder(_), Some(s)) => crate::sidebar::glyph(&s, true, 13., &p).into_any_element(),
        (Place::Folder(_), None) => plain(IconName::Folder),
    };
    let colour = match row.style.and_then(|s| s.color) {
        Some(c) => crate::item_style::resolve_color(c, &p),
        None if selected => p.fg,
        None => p.muted,
    };
    let (tint, hover) = (p.accent.opacity(0.16), p.border.opacity(0.5));
    let pill = div()
        .id(("library-row", ix))
        .debug_selector(move || format!("library-row-{ix}"))
        .mx(px(6.))
        .h(px(ROW_H - 2.))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .pl(px(crate::sidebar::row_indent(row.depth)))
        .pr(px(6.))
        .rounded(px(6.))
        .cursor_pointer()
        .child(chevron)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(p.ui_font)
                .text_size(px(12.))
                .text_color(colour)
                .child(display_label(&row.label)),
        )
        .on_click(cx.listener(move |w, _, _, cx| w.select_place(ix, cx)));
    let pill = if selected { pill.bg(tint) } else { pill.hover(move |d| d.bg(hover)) };
    div().w_full().h(px(ROW_H)).flex().flex_col().justify_center().child(pill).into_any_element()
}

const TITLE_H: f32 = 18.;
const LINE_H: f32 = 16.;
const EXCERPT_LINES: usize = 3;
const TAGS_H: f32 = 16.;
const CARD_PAD: f32 = 12.;
const CARD_PART_GAP: f32 = 4.;
const CARD_GAP: f32 = 8.;
/// The list measures one item and gives every card its height: three excerpt lines and the tag row are
/// reserved even when empty (the 2 is the border).
const CARD_H: f32 = TITLE_H + LINE_H * EXCERPT_LINES as f32 + TAGS_H + 2. * CARD_PART_GAP + 2. * CARD_PAD + 2.;

/// One card: a rounded sheet. Tint and click are on the sheet, never on the full-width item around it, whose
/// padding makes the gap between cards.
fn card_item(ix: usize, card: Card, selected: bool, p: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let chips = card.tags.iter().enumerate().map(|(t, tag)| {
        div()
            .debug_selector(move || format!("card-tag-{ix}-{t}"))
            .flex_none()
            .h(px(TAGS_H))
            .px(px(7.))
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(p.border)
            .bg(p.fg.opacity(0.03))
            .text_size(px(10.))
            .text_color(p.muted)
            .child(display_label(tag))
    });
    let (hover, rel) = (p.border.opacity(0.5), card.rel);
    let sheet = div()
        .id(("card-file", ix))
        .debug_selector(move || format!("card-file-{ix}"))
        .size_full()
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_PART_GAP))
        .overflow_hidden()
        .rounded(px(10.))
        .border_1()
        .cursor_pointer()
        .font_family(p.ui_font)
        .child(
            div()
                .debug_selector(move || format!("card-title-{ix}"))
                .flex_none()
                .h(px(TITLE_H))
                .line_height(px(TITLE_H))
                .truncate()
                .font_weight(FontWeight::BOLD)
                .text_size(px(12.5))
                .text_color(p.fg)
                .child(display_label(&card.title)),
        )
        .child(
            div()
                .debug_selector(move || format!("card-excerpt-{ix}"))
                .flex_none()
                .w_full()
                .h(px(LINE_H * EXCERPT_LINES as f32))
                .line_height(px(LINE_H))
                .line_clamp(EXCERPT_LINES)
                .text_ellipsis()
                .text_size(px(11.5))
                .text_color(p.muted)
                .child(display_label(&card.excerpt)),
        )
        .child(div().flex_none().h(px(TAGS_H)).flex().flex_row().gap(px(4.)).overflow_hidden().children(chips))
        .on_click(cx.listener(move |w, _, window, cx| w.open_file(&rel, window, cx)));
    let sheet = if selected {
        sheet.bg(p.accent.opacity(0.16)).border_color(p.accent.opacity(0.5))
    } else {
        sheet.bg(p.bg_alt).border_color(p.border.opacity(0.6)).hover(move |d| d.bg(hover))
    };
    div().w_full().h(px(CARD_H + CARD_GAP)).px(px(CARD_GAP)).py(px(CARD_GAP / 2.)).child(sheet).into_any_element()
}

/// The library column and the cards column, side by side, each with its resize handle.
pub(crate) fn columns(w: &Workspace, p: Palette, cx: &mut Context<Workspace>) -> Div {
    let library = uniform_list(
        "library-list",
        w.library_rows().len(),
        cx.processor(move |w: &mut Workspace, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|ix| {
                    let row = w.library_rows().get(ix)?.clone();
                    let selected = row.place == *w.library_place();
                    Some(library_row(ix, &row, selected, p, cx))
                })
                .collect::<Vec<_>>()
        }),
    )
    .size_full();
    let cards: AnyElement = if w.place_files().is_empty() && !w.filter_input().read(cx).value().is_empty() {
        crate::sidebar::empty("Nothing matches".to_string(), p).into_any_element()
    } else {
        uniform_list(
            "cards-list",
            w.place_files().len(),
            cx.processor(move |w: &mut Workspace, range: std::ops::Range<usize>, _, cx| {
                let active = w.active_rel(cx);
                range
                    .filter_map(|ix| {
                        let card = w.card(ix)?;
                        let selected = active.as_ref() == Some(&card.rel);
                        Some(card_item(ix, card, selected, p, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .into_any_element()
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_row()
        .child(
            div()
                .debug_selector(|| "library".to_string())
                .relative()
                .w(px(w.library_w()))
                .h_full()
                .flex_none()
                .border_r_1()
                .border_color(p.border)
                .pt(px(4.))
                .child(library)
                .child(resize_handle("library-resize", ResizeHandle::Library, cx)),
        )
        .child(
            div()
                .debug_selector(|| "cards".to_string())
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(px(14.))
                        .py(px(4.))
                        .truncate()
                        .font_family(p.ui_font)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(w.library_place().label()),
                )
                .child(div().flex_1().min_h_0().child(cards))
                .child(resize_handle("cards-resize", ResizeHandle::Cards, cx)),
        )
}
