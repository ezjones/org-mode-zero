//! Ports of the fold-animation maths tests (usize depths).
use en_app::fold_anim::{apply, changed_rows, ease_out, fold_height, row_factors, row_px, running, snaps, Tween, DURATION_MS, SNAP_ROWS};
use std::collections::BTreeMap;

fn k(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn progress_follows_the_start_time() {
    let t = Tween::new(true, 1000);
    assert_eq!(t.value(1000), 0.);
    assert_eq!(t.value(500), 0., "a clock before the start reads the start");
    let mid = t.value(1000 + DURATION_MS / 2);
    assert!(mid > 0.5 && mid < 1., "ease-out is past halfway at half the time: {mid}");
    assert_eq!(t.value(1000 + DURATION_MS), 1.);
    assert_eq!(t.value(9999), 1.);
    assert!(!t.done(1000 + DURATION_MS - 1));
    assert!(t.done(1000 + DURATION_MS));
    let c = Tween::new(false, 0);
    assert_eq!(c.value(0), 1.);
    assert_eq!(c.value(DURATION_MS), 0.);
    assert!(c.value(DURATION_MS / 2) < 0.5);
}

#[test]
fn ease_out_is_monotone_and_pinned() {
    assert_eq!(ease_out(0.), 0.);
    assert_eq!(ease_out(1.), 1.);
    assert_eq!(ease_out(2.), 1.);
    assert!(ease_out(0.25) < ease_out(0.5) && ease_out(0.5) < ease_out(0.75));
}

#[test]
fn a_reversal_starts_from_where_it_is() {
    let t = Tween::new(true, 0);
    let at = DURATION_MS / 3;
    let here = t.value(at);
    let r = t.reversed(at);
    assert!(!r.opening());
    assert!((r.value(at) - here).abs() < 1e-5, "no jump at the click");
    assert!(r.dur_ms < DURATION_MS, "it has less far to go");
    assert_eq!(r.value(at + r.dur_ms), 0.);
    let back = r.reversed(at + 5);
    assert!(back.opening());
}

#[test]
fn the_snap_threshold_and_the_row_diff() {
    assert!(!snaps(SNAP_ROWS));
    assert!(snaps(SNAP_ROWS + 1));
    assert_eq!(changed_rows(&k(&["a", "b"]), &k(&["a", "b", "c", "d"])), 2);
    assert_eq!(changed_rows(&k(&["a", "b", "c"]), &k(&["a"])), 2);
    assert_eq!(changed_rows(&k(&["a"]), &k(&["a"])), 0);
}

#[test]
fn apply_starts_reverses_and_snaps() {
    let mut m = BTreeMap::new();
    apply(&mut m, 10, &[("act:1".into(), true)], 3);
    assert_eq!(m["act:1"], Tween::new(true, 10));
    apply(&mut m, 10 + 60, &[("act:1".into(), false)], 3);
    assert!(!m["act:1"].opening());
    assert!((m["act:1"].value(70) - Tween::new(true, 10).value(70)).abs() < 1e-5);
    apply(&mut m, 100, &[("act:1".into(), true), ("act:2".into(), true)], SNAP_ROWS + 1);
    assert!(m.is_empty(), "a big change snaps and leaves nothing running");
}

#[test]
fn rows_under_a_running_tween_scale_and_others_do_not() {
    let keys = k(&["act:1", "chapter:1", "sheet:a", "act:2", "chapter:2"]);
    let depths = [0usize, 1, 2, 0, 1];
    let mut m = BTreeMap::new();
    m.insert("act:1".to_string(), Tween::new(true, 0));
    let f = row_factors(&keys, &depths, &m, 0);
    assert_eq!(f, vec![1., 0., 0., 1., 1.], "the act itself stays; its descendants are at 0; the next act is untouched");
    let f = row_factors(&keys, &depths, &m, DURATION_MS);
    assert_eq!(f, vec![1.; 5]);
    // nested: the chapter's own tween multiplies in.
    m.insert("chapter:1".to_string(), Tween::new(false, 0));
    let half = DURATION_MS / 2;
    let f = row_factors(&keys, &depths, &m, half);
    let (a, c) = (m["act:1"].value(half), m["chapter:1"].value(half));
    assert!((f[2] - a * c).abs() < 1e-5);
    assert!((f[1] - a).abs() < 1e-5);
}

#[test]
fn frames_are_wanted_only_while_something_runs() {
    let mut m = BTreeMap::new();
    assert!(!running(&m, 0));
    m.insert("a".to_string(), Tween::new(true, 0));
    assert!(running(&m, DURATION_MS - 1));
    assert!(!running(&m, DURATION_MS));
}

#[test]
fn fold_height_is_a_function_of_elapsed_time_and_lands_exactly() {
    for opening in [true, false] {
        let target = if opening { 24. } else { 0. };
        let start = if opening { 0. } else { 24. };
        assert_eq!(fold_height(opening, 0, DURATION_MS, 24.), start);
        assert_eq!(fold_height(opening, DURATION_MS, DURATION_MS, 24.), target, "exactly the target, not near it");
        assert_eq!(fold_height(opening, DURATION_MS + 1000, DURATION_MS, 24.), target);
        // Monotone toward the target, sampled at an uneven, slow frame cadence: elapsed time alone decides.
        let mut last = start;
        for ms in [0, 7, 40, 41, 120, 150, 179, 180] {
            let h = fold_height(opening, ms, DURATION_MS, 24.);
            assert!(if opening { h >= last } else { h <= last }, "{ms}: {h} vs {last}");
            last = h;
        }
    }
}

#[test]
fn a_tween_height_agrees_with_fold_height() {
    let t = Tween::new(true, 1000);
    for dt in [0, 30, 90, 179, 180, 500] {
        assert_eq!(t.height(1000 + dt, 24.), fold_height(true, dt, DURATION_MS, 24.));
    }
}

#[test]
fn a_finished_row_is_exactly_its_laid_out_height() {
    assert_eq!(row_px(24., 1.), 24.);
    assert_eq!(row_px(24., 0.), 0.);
    assert_eq!(row_px(24., 0.5), 12.);
    assert_eq!(row_px(24., 1.3), 24., "never taller than layout");
    assert_eq!(row_px(24., -0.2), 0.);
}
