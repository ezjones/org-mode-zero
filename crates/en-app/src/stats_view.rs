//! Draws the properties panel's "Writing Stats" section; its content is `properties::StatsSection`.
use crate::properties::{StatsRow, StatsSection};
use crate::status_ring::progress_ring;
use crate::theme::Palette;
use gpui_kit::*;

const RING_PX: f32 = 14.;

pub(crate) fn section(s: StatsSection, p: &Palette) -> impl IntoElement {
    // The counts wrap inside the panel's width: a cut-off line would hide the reading time.
    let line = |text: String| div().min_w_0().child(text);
    let row = |row: StatsRow, ring_selector: &'static str| {
        let ring = row.ring.map(|r| {
            div()
                .debug_selector(move || ring_selector.to_string())
                .flex()
                .items_center()
                .gap_2()
                .child(progress_ring(r.fraction, r.complete, RING_PX, p.accent, p.border, p.bg))
                .child(line(r.text).text_color(p.muted))
        });
        div().flex().flex_col().child(line(row.text)).children(ring)
    };
    div()
        .debug_selector(|| "writing-stats".to_string())
        .mt_3()
        .pt_2()
        .border_t_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_color(p.muted).child("Writing Stats"))
        .child(row(s.file, "stats-ring-file"))
        .child(row(s.heading, "stats-ring-heading"))
        .children(s.selection.map(line))
}
