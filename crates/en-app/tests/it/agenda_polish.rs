//! Issue #426: Geist for the agenda in every theme, and the mockup's header texts. State only, never metrics.
use en_app::agenda_visual::{Summary, eyebrow};
use org_core::Date;

#[test]
fn palette_gives_geist_ui_families_in_every_theme() {
    for id in en_app::doom::themes().iter().map(|t| t.id) {
        let p = en_app::theme::palette_of(en_app::doom::theme(id).unwrap());
        assert_eq!((p.ui_font, p.ui_mono_font), ("Geist", "Geist Mono"), "{id}");
    }
    let doom = en_app::theme::palette_of(en_app::doom::theme("doom-one").unwrap());
    assert_eq!(doom.text_font, "iA Writer Quattro S", "the notes keep the theme's font");
}

#[test]
fn header_texts_follow_the_mockup() {
    let s = Summary { items: 7, done: 3, deadlines: 2, next: Some(("Draft chapter 4".into(), 25)) };
    assert_eq!(s.text(), "7 things today, 3 done \u{b7} 2 deadlines this week \u{b7} next: Draft chapter 4 in 25 min");
    let one = Summary { items: 1, done: 0, deadlines: 1, next: None };
    assert_eq!(one.text(), "1 thing today, 0 done \u{b7} 1 deadline this week");
    let today = Date { year: 2026, month: 12, day: 1 };
    assert_eq!(eyebrow(today, today), "TODAY \u{b7} WEEK 49");
    assert_eq!(eyebrow(Date { year: 2026, month: 12, day: 2 }, today), "WEEK 49");
    assert_eq!(eyebrow(Date { year: 2027, month: 1, day: 1 }, today), "WEEK 53");
    // Every view has its eyebrow (so the header keeps its height) and the mockups' titles.
    use en_app::agenda_view::ViewId;
    use en_app::agenda_visual::{header_eyebrow, header_title};
    use org_index::Span;
    let week = ViewId::Agenda { start: Date { year: 2026, month: 11, day: 30 }, span: Span::Week };
    let month = ViewId::Agenda { start: Date { year: 2026, month: 12, day: 1 }, span: Span::Month };
    assert_eq!(header_eyebrow(&week, today), "WEEK 49");
    assert_eq!(header_title(&week, &[]), "30 November \u{2013} 6 December");
    let mid = ViewId::Agenda { start: Date { year: 2026, month: 12, day: 7 }, span: Span::Week };
    assert_eq!(header_title(&mid, &[]), "7 \u{2013} 13 December");
    assert_eq!(header_eyebrow(&month, today), "2026");
    assert_eq!(header_title(&month, &[]), "December");
    assert_eq!(header_eyebrow(&ViewId::Todo, today), "TODO LIST");
    assert_eq!(header_eyebrow(&ViewId::Match("+work".into()), today), "MATCH");
    assert_eq!(header_title(&ViewId::Match("+work".into()), &[]), "+work");
}

#[test]
fn progress_ring_fraction_is_done_over_total() {
    use en_app::agenda_day::ring_fraction;
    assert_eq!(ring_fraction(0, 17), 0.);
    assert_eq!(ring_fraction(3, 12), 0.25);
    assert_eq!(ring_fraction(0, 0), 0.);
    assert_eq!(ring_fraction(5, 5), 1.);
}

#[test]
fn schedule_spans_eight_to_eighteen_or_the_timed_items_when_wider() {
    use en_app::agenda_day::schedule_hours;
    assert_eq!(schedule_hours(&[]), None);
    assert_eq!(schedule_hours(&[(600, 630), (990, 1050)]), Some((8, 18)));
    assert_eq!(schedule_hours(&[(420, 480), (1200, 1260)]), Some((7, 21)));
    assert_eq!(schedule_hours(&[(1380, 1440)]), Some((8, 24)));
}

#[test]
fn schedule_lanes_split_only_blocks_that_overlap() {
    use en_app::agenda_day::assign_lanes;
    // 09:00-09:30, 10:00-11:30 alone; 16:30-17:30 and 17:00-17:30 overlap.
    let spans = [(540, 570), (600, 690), (990, 1050), (1020, 1050)];
    assert_eq!(assign_lanes(&spans), vec![(0, 1), (0, 1), (0, 2), (1, 2)]);
}

#[test]
fn categories_never_take_the_alarm_colours() {
    // Red and orange (swatches 0 and 1) mean overdue and deadline; a category is one of the calm hues.
    for name in ["work", "writing", "health", "home", "money", "projects", "agenda", "reading", "x", ""] {
        let i = en_app::agenda_visual::category_index(name);
        assert!(i >= 2 && i <= 7, "{name}: swatch {i}");
    }
}
