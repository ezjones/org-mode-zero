use org_core::*;

/// Text with one `‸` marking the caret: (text without it, caret offset).
fn split(t: &str) -> (String, usize) {
    let at = t.find('‸').expect("caret marker");
    (t.replacen('‸', "", 1), at)
}

fn d(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

/// Run an op at the marked caret; the result text with `‸` at the new caret.
fn run(t: &str, f: impl Fn(&Document, usize) -> Result<OpResult, OpError>) -> String {
    let (text, at) = split(t);
    let r = f(&d(&text), at).expect("op failed");
    let out = apply_splices(&text, &r.splices);
    format!("{}‸{}", &out[..r.caret], &out[r.caret..])
}

fn up(t: &str) -> String {
    run(t, |d, at| change_field(d, at, 1))
}
fn down(t: &str) -> String {
    run(t, |d, at| change_field(d, at, -1))
}
fn right(t: &str) -> String {
    run(t, |d, at| shift_day(d, at, 1))
}
fn left(t: &str) -> String {
    run(t, |d, at| shift_day(d, at, -1))
}

fn ts(t: &str) -> Option<Timestamp> {
    Timestamp::parse_at(t, 0)
}

#[test]
fn parse_forms() {
    let t = ts("<2026-11-21 Sat>").unwrap();
    assert_eq!((t.range.clone(), t.active, t.date, t.time, t.end_time), (0..16, true, (2026, 11, 21), None, None));
    let t = ts("[2026-11-21 Sat 10:00]").unwrap();
    assert_eq!((t.active, t.time, t.end_time), (false, Some((10, 0)), None));
    let t = ts("<2026-11-21 Sat 10:00-11:30>").unwrap();
    assert_eq!((t.time, t.end_time), (Some((10, 0)), Some((11, 30))));
    let t = ts("<2026-11-21>").unwrap();
    assert_eq!((t.date, t.time), ((2026, 11, 21), None));
    let t = ts("<2026-11-21 Sat 10:00 +1w -2d>").unwrap();
    assert_eq!(t.repeater, Some((22..25, '+', 1, 'w')));
    assert_eq!(t.warning, Some((26..29, 2, 'd')));
    assert_eq!(ts("<2026-11-21 Sat ++1d>").unwrap().repeater.unwrap().1, 'c');
    assert_eq!(ts("<2026-11-21 Sat .+12m>").unwrap().repeater, Some((16..21, 'r', 12, 'm')));
    assert_eq!(ts("<2026-11-21 Sat --3w>").unwrap().warning.unwrap().1, 3);
    assert_eq!(ts("<2026-11-21 Sat -3w +1y>").unwrap().repeater.unwrap().3, 'y');
    // Only the stamp itself is read, the rest of the line is not.
    assert_eq!(Timestamp::parse_at("x <2026-11-21 Sat>--<2026-11-24 Tue>", 2).unwrap().range, 2..18);
    assert_eq!(Timestamp::parse_at("x <2026-11-21 Sat>--<2026-11-24 Tue>", 20).unwrap().date, (2026, 11, 24));
    for bad in ["<foo>", "<2026-11-21 Sat]", "[2026-11-21 Sat>", "<2026-13-01 Sun>", "<2026-00-01>", "<2026-11-32>", "<2026-11-21 Sat 25:00>",
        "<2026-11-21 Sat 10:61>", "<2026-11-21 Sat +1x>", "<2026-11-21 Sat +w>", "<2026-11-21 Sat", "<>", "[X]", "[1/2]", "<2026-11-21 Sat +1w +2w>"]
    {
        assert_eq!(ts(bad), None, "{bad}");
    }
}

#[test]
fn timestamp_at_edges() {
    let t = "Due <2026-11-21 Sat> ok";
    let d0 = d(t);
    assert_eq!(timestamp_at(&d0, 3), None);
    for at in [4, 5, 12, 19, 20] {
        assert_eq!(timestamp_at(&d0, at).unwrap().range, 4..20, "caret {at}");
    }
    assert_eq!(timestamp_at(&d0, 21), None);
    // In an item line, a heading line and a CRLF line.
    let item = d("- call <2026-11-21 Sat> now\n");
    assert_eq!(timestamp_at(&item, 10).unwrap().date, (2026, 11, 21));
    assert_eq!(timestamp_at(&item, 2), None);
    let head = d("* TODO ship [2026-11-21 Sat 10:00] it :tag:\n");
    assert!(!timestamp_at(&head, 14).unwrap().active);
    let crlf = d("Due <2026-11-21 Sat>\r\nnext <2026-11-22 Sun>\r\n");
    assert_eq!(timestamp_at(&crlf, 20).unwrap().range, 4..20);
    assert_eq!(timestamp_at(&crlf, 22), None);
    assert_eq!(timestamp_at(&crlf, 30).unwrap().date, (2026, 11, 22));
    // A range: each side is its own stamp; the separator is neither.
    let r = d("Due <2026-11-21 Sat>--<2026-11-24 Tue> ok");
    assert_eq!(timestamp_at(&r, 8).unwrap().date, (2026, 11, 21));
    assert_eq!(timestamp_at(&r, 30).unwrap().date, (2026, 11, 24));
    assert_eq!(timestamp_at(&r, 21), None);
    // Not a timestamp: a link, a checkbox.
    assert_eq!(timestamp_at(&d("- [ ] [[x][y]] z\n"), 8), None);
}

#[test]
fn change_day_keeps_repeater_and_time() {
    assert_eq!(up("Due <2026-11-2‸1 Sat 10:00-11:30 +1w -2d> ok"), "Due <2026-11-2‸2 Sun 10:00-11:30 +1w -2d> ok");
    assert_eq!(down("Due <2026-11-2‸1 Sat 10:00-11:30 +1w -2d> ok"), "Due <2026-11-2‸0 Fri 10:00-11:30 +1w -2d> ok");
    assert_eq!(up("Due <2026-11-3‸0 Mon>"), "Due <2026-12-0‸1 Tue>");
    assert_eq!(down("Due <2026-01-0‸1 Thu>"), "Due <2025-12-3‸1 Wed>");
    assert_eq!(up("Due <2028-02-2‸9 Tue>"), "Due <2028-03-0‸1 Wed>");
    assert_eq!(up("Due [2026-11-2‸1 Sat]"), "Due [2026-11-2‸2 Sun]");
}

#[test]
fn change_month_clamps_day() {
    // Emacs 30.2 does not clamp: the day overflows into the next month (Jan 31 + 1 month is Mar 3).
    assert_eq!(up("<2026-0‸1-31 Sat>"), "<2026-0‸3-03 Tue>");
    assert_eq!(down("<2026-0‸3-31 Tue>"), "<2026-0‸3-03 Tue>");
    assert_eq!(up("<2026-1‸2-15 Tue>"), "<2027-0‸1-15 Fri>");
    assert_eq!(down("<2028-0‸3-29 Wed>"), "<2028-0‸2-29 Tue>");
    assert_eq!(up("<202‸8-02-29 Tue>"), "<202‸9-03-01 Thu>");
}

#[test]
fn weekday_recomputed() {
    assert_eq!(up("<2026-11-21 S‸at>"), "<2026-11-22 S‸un>");
    assert_eq!(down("<2026-11-23 M‸on>"), "<2026-11-22 S‸un>");
    // A stamp written without a weekday name gets one when its date changes.
    assert_eq!(up("<2026-11-2‸1>"), "<2026-11-2‸2 Sun>");
    // A wrong weekday name is corrected with the date, and left alone otherwise.
    assert_eq!(up("<2026-11-2‸1 Mon 10:00>"), "<2026-11-2‸2 Sun 10:00>");
    assert_eq!(weekday(2026, 11, 21), 5);
    assert_eq!(weekday(1970, 1, 1), 3);
    assert_eq!(weekday(2000, 2, 29), 1);
    assert_eq!(weekday(1900, 3, 1), 3);
    assert_eq!((days_in_month(2028, 2), days_in_month(2026, 2), days_in_month(1900, 2), days_in_month(2000, 2)), (29, 28, 28, 29));
    assert_eq!((days_in_month(2026, 4), days_in_month(2026, 12)), (30, 31));
}

#[test]
fn range_changes_one_side() {
    assert_eq!(up("Due <2026-11-2‸1 Sat>--<2026-11-24 Tue> ok"), "Due <2026-11-2‸2 Sun>--<2026-11-24 Tue> ok");
    assert_eq!(up("Due <2026-11-21 Sat>--<2026-11-2‸4 Tue> ok"), "Due <2026-11-21 Sat>--<2026-11-2‸5 Wed> ok");
    assert_eq!(down("Due <2026-11-21 Sat>--<2026-‸11-24 Tue> ok"), "Due <2026-11-21 Sat>--<2026-‸10-24 Sat> ok");
    assert_eq!(left("Due <2026-11-21 Sat>--<2026-11-2‸4 Tue> ok"), "Due <2026-11-21 Sat>--<2026-11-2‸3 Mon> ok");
    // The separator is on no stamp.
    let t = d("Due <2026-11-21 Sat>--<2026-11-24 Tue> ok");
    assert_eq!(change_field(&t, 21, 1), Err(OpError::NotOnTimestamp));
}

#[test]
fn hour_wraps_into_next_day() {
    assert_eq!(up("<2026-11-21 Sat 2‸3:30>"), "<2026-11-22 Sun 0‸0:30>");
    assert_eq!(down("<2026-11-21 Sat 0‸0:30>"), "<2026-11-20 Fri 2‸3:30>");
    // A time range moves as a whole by the start's hour, but only the end by its own hour.
    assert_eq!(up("<2026-11-21 Sat 1‸0:00-11:30>"), "<2026-11-21 Sat 1‸1:00-12:30>");
    assert_eq!(up("<2026-11-21 Sat 10:00-1‸1:30>"), "<2026-11-21 Sat 10:00-1‸2:30>");
    assert_eq!(up("<2026-11-21 Sat 10:00-11:3‸0>"), "<2026-11-21 Sat 10:00-11:3‸1>");
    // Minutes step by five from the start time, rounding to a multiple of five.
    assert_eq!(up("<2026-11-21 Sat 10:0‸3>"), "<2026-11-21 Sat 10:0‸5>");
    assert_eq!(down("<2026-11-21 Sat 10:0‸3>"), "<2026-11-21 Sat 10:0‸0>");
    assert_eq!(down("<2026-11-21 Sat 10:0‸0-11:30>"), "<2026-11-21 Sat 09:5‸5-11:25>");
    assert_eq!(up("<2026-11-21 Sat 23:5‸5>"), "<2026-11-22 Sun 00:0‸0>");
}

#[test]
fn repeater_unit_cycles_h_d_w_m_y() {
    let r = |u: char, f: fn(&str) -> String| f(&format!("<2026-11-21 Sat +1‸{u}>"));
    assert_eq!(r('d', up), "<2026-11-21 Sat +1‸w>");
    assert_eq!(r('w', up), "<2026-11-21 Sat +1‸m>");
    assert_eq!(r('m', up), "<2026-11-21 Sat +1‸y>");
    assert_eq!(r('y', up), "<2026-11-21 Sat +1‸y>");
    assert_eq!(r('y', down), "<2026-11-21 Sat +1‸m>");
    assert_eq!(r('w', down), "<2026-11-21 Sat +1‸d>");
    assert_eq!(r('d', down), "<2026-11-21 Sat +1‸d>");
    // Emacs 30.2 leaves an hour unit alone.
    assert_eq!(r('h', up), "<2026-11-21 Sat +1‸h>");
    assert_eq!(r('h', down), "<2026-11-21 Sat +1‸h>");
    // The value steps by one and never goes below one; the sign and `++` / `.+` repeaters do not move.
    assert_eq!(up("<2026-11-21 Sat ‸+1w -2d>"), "<2026-11-21 Sat ‸+1w -2d>");
    assert_eq!(down("<2026-11-21 Sat ‸+1w -2d>"), "<2026-11-21 Sat ‸+1w -2d>");
    assert_eq!(up("<2026-11-21 Sat 10:00 +‸1w -2d>"), "<2026-11-21 Sat 10:00 +‸2w -2d>");
    assert_eq!(down("<2026-11-21 Sat +‸1w>"), "<2026-11-21 Sat +‸1w>");
    assert_eq!(up("<2026-11-21 Sat +9‸w>"), "<2026-11-21 Sat +9‸m>");
    assert_eq!(up("<2026-11-21 Sat +‸9w>"), "<2026-11-21 Sat +‸10w>");
    assert_eq!(up("<2026-11-21 Sat ++1‸d>"), "<2026-11-21 Sat ++1‸d>");
    assert_eq!(up("<2026-11-21 Sat .+1‸m>"), "<2026-11-21 Sat .+1‸m>");
    // The warning: value by one, unit through d w m y, the sign stays.
    assert_eq!(up("<2026-11-21 Sat +1w -‸2d>"), "<2026-11-21 Sat +1w -‸3d>");
    assert_eq!(down("<2026-11-21 Sat +1w -‸2d>"), "<2026-11-21 Sat +1w -‸1d>");
    assert_eq!(up("<2026-11-21 Sat +1w -2‸d>"), "<2026-11-21 Sat +1w -2‸w>");
    assert_eq!(down("<2026-11-21 Sat +1w -2‸d>"), "<2026-11-21 Sat +1w -2‸d>");
    assert_eq!(up("<2026-11-21 Sat +1w ‸-2d>"), "<2026-11-21 Sat +1w ‸-2d>");
}

#[test]
fn caret_stays_on_field() {
    // On a field's trailing separator the caret lands on the field's last character.
    assert_eq!(up("<2026-11-21 Sat 10:00‸-11:30>"), "<2026-11-21 Sat 10:0‸5-11:35>");
    assert_eq!(down("<2026-11-21 Sat 10:00‸-11:30>"), "<2026-11-21 Sat 09:5‸5-11:25>");
    // Brackets toggle the type; the caret stays.
    assert_eq!(up("Due ‸<2026-11-21 Sat 10:00 +1w> ok"), "Due ‸[2026-11-21 Sat 10:00 +1w] ok");
    assert_eq!(down("Due <2026-11-21 Sat 10:00 +1w‸> ok"), "Due [2026-11-21 Sat 10:00 +1w‸] ok");
    assert_eq!(up("Due [2026-11-21 Sat]‸ ok"), "Due [2026-11-21 Sat]‸ ok");
    assert_eq!(up("Due <2026-11-21 Sat>‸ ok"), "Due <2026-11-21 Sat>‸ ok");
    // A BOM is never touched.
    assert_eq!(up("\u{feff}Due <2026-11-2‸1 Sat> ok"), "\u{feff}Due <2026-11-2‸2 Sun> ok");
    // The year's own field keeps the caret too.
    assert_eq!(up("<20‸26-11-21 Sat>"), "<20‸27-11-21 Sun>");
    // On the separator after the year the caret lands on the last digit (as the golden shows for minutes).
    assert_eq!(down("<2026‸-11-21 Sat>"), "<202‸5-11-21 Fri>");
}

#[test]
fn unparsable_field_refused() {
    for t in ["<2026-13-0‸1 Sun>", "<2026-02-4‸5>", "<2026-11-21 Sat 25:‸00>", "<2026-11-21 Sat +‸1x>"] {
        let (text, at) = split(t);
        let doc = d(&text);
        assert_eq!(change_field(&doc, at, 1), Err(OpError::NotOnTimestamp), "{t}");
        assert_eq!(shift_day(&doc, at, 1), Err(OpError::NotOnTimestamp), "{t}");
    }
}

#[test]
fn shift_day_ignores_field() {
    assert_eq!(right("<20‸26-11-21 Sat 10:00-11:30 +1w>"), "<20‸26-11-22 Sun 10:00-11:30 +1w>");
    assert_eq!(left("<2026-11-21 Sat 10:‸00>"), "<2026-11-20 Fri 10:‸00>");
    assert_eq!(right("<2026-11-21 Sat +1‸w>"), "<2026-11-22 Sun +1‸w>");
    assert_eq!(right("<2026-11-21 Sat -2‸d>"), "<2026-11-22 Sun -2‸d>");
    assert_eq!(left("[2026-11-0‸1 Sun]"), "[2026-10-3‸1 Sat]");
    assert_eq!(right("<2026-11-30 Mon>‸"), "<2026-12-01 Tue>‸");
    assert_eq!(right("‸<2026-11-21 Sat>"), "‸<2026-11-22 Sun>");
}

#[test]
fn shift_not_on_timestamp_is_message() {
    let doc = d("plain text <foo> here\n");
    for at in [0, 6, 12] {
        assert_eq!(shift_day(&doc, at, 1), Err(OpError::NotOnTimestamp));
        assert_eq!(change_field(&doc, at, -1), Err(OpError::NotOnTimestamp));
    }
    assert_eq!(OpError::NotOnTimestamp.message(), "Not on a timestamp");
    let doc = d("Due <2026-11-21 Sat> ok");
    assert_eq!(shift_day(&doc, 3, 1), Err(OpError::NotOnTimestamp));
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn random_stamp(r: &mut Rng) -> String {
    let y = 1900 + r.below(300) as i32;
    let m = 1 + r.below(12) as u8;
    let dd = 1 + r.below(days_in_month(y, m) as u64) as u8;
    let (o, c) = if r.below(2) == 0 { ('<', '>') } else { ('[', ']') };
    let mut s = format!("{o}{y:04}-{m:02}-{dd:02} {}", DAYS[weekday(y, m, dd) as usize]);
    if r.below(2) == 0 {
        s += &format!(" {:02}:{:02}", r.below(24), r.below(60));
        if r.below(2) == 0 {
            s += &format!("-{:02}:{:02}", r.below(24), r.below(60));
        }
    }
    let u = |r: &mut Rng| ['h', 'd', 'w', 'm', 'y'][r.below(5) as usize];
    if r.below(2) == 0 {
        s += &format!(" {}{}{}", ["+", "++", ".+"][r.below(3) as usize], 1 + r.below(120), u(r));
    }
    if r.below(2) == 0 {
        s += &format!(" -{}{}", 1 + r.below(30), u(r));
    }
    s.push(c);
    s
}

#[test]
fn roundtrip_format_is_identity() {
    let mut r = Rng(11);
    for _ in 0..2000 {
        let s = random_stamp(&mut r);
        let t = Timestamp::parse_at(&s, 0).unwrap_or_else(|| panic!("{s} does not parse"));
        assert_eq!(t.range, 0..s.len(), "{s}");
        assert_eq!(t.format(), s);
        // And at an offset inside a longer text.
        let long = format!("- x {s} y");
        let t = Timestamp::parse_at(&long, 4).unwrap();
        assert_eq!(t.range, 4..4 + s.len());
        assert_eq!(t.format(), s);
        assert!(t.fields.windows(2).all(|w| w[0].1.end <= w[1].1.start), "fields in text order: {s}");
    }
}

#[test]
fn splices_stay_inside_the_stamp() {
    let mut r = Rng(99);
    for _ in 0..3000 {
        let a = random_stamp(&mut r);
        let b = random_stamp(&mut r);
        let nl = ["\n", "\r\n"][r.below(2) as usize];
        let (pre, post) = ("\u{feff}* TODO caf\u{e9} ", " tail");
        let text = format!("{pre}{a}--{b}{post}{nl}next <2026-11-21 Sat>{nl}");
        let doc = d(&text);
        let at = r.below((pre.len() + a.len() + 2 + b.len() + post.len() + 1) as u64) as usize;
        let delta = [-2, -1, 1, 2][r.below(4) as usize];
        let res = if r.below(2) == 0 { change_field(&doc, at, delta) } else { shift_day(&doc, at, delta) };
        let Ok(res) = res else {
            assert!(timestamp_at(&doc, at).is_none(), "refused on a stamp at {at} in {text:?}");
            continue;
        };
        let st = timestamp_at(&doc, at).unwrap();
        for s in &res.splices {
            assert!(s.from >= st.range.start && s.to <= st.range.end, "splice {s:?} leaves {:?} in {text:?}", st.range);
            assert!(!s.insert.contains(['\n', '\r']));
        }
        let out = apply_splices(&text, &res.splices);
        assert!(out.starts_with('\u{feff}') && out.ends_with(&format!("{nl}next <2026-11-21 Sat>{nl}")));
        assert!(out.is_char_boundary(res.caret) && res.caret >= 3, "caret {} in {out:?}", res.caret);
        // The result is again well-formed.
        let after = timestamp_at(&d(&out), res.caret).unwrap_or_else(|| panic!("no stamp at caret in {out:?}"));
        assert_eq!(after.format().len(), out[after.range.clone()].len());
    }
}

#[test]
fn long_day_name_does_not_underflow() {
    let t = "<2026-11-21 Saturday 10:00>";
    let r = shift_day(&d(t), 23, 1).expect("shift");
    let out = apply_splices(t, &r.splices);
    assert!(out.is_char_boundary(r.caret) && r.caret <= out.len());
}

#[test]
fn offsets_inside_multibyte_chars_and_bom_do_not_panic() {
    let t = "\u{e9} <2026-11-21 Sat>";
    assert!(timestamp_at(&d(t), 1).is_none());
    assert!(change_field(&d(t), 1, 1).is_err());
    let b = "\u{feff}<2026-11-21 Sat>";
    for at in 0..3 {
        let _ = timestamp_at(&d(b), at);
        let _ = change_field(&d(b), at, 1);
        let _ = shift_day(&d(b), at, 1);
    }
}

#[test]
fn caret_inside_long_day_name_stays_in_text() {
    let t = "<2026-11-21 Saturday>";
    let r = shift_day(&d(t), 19, 1).expect("shift");
    let out = apply_splices(t, &r.splices);
    assert!(r.caret <= out.len() && out.is_char_boundary(r.caret), "caret {} in {out:?}", r.caret);
}

#[test]
fn caret_inside_multibyte_day_name_is_on_a_char_boundary() {
    let t = "<2026-11-21 \u{421}\u{443}\u{431}\u{431}\u{43e}\u{442}\u{430}>\u{65e5}\u{65e5}\u{65e5}\u{65e5}";
    let doc = d(t);
    for at in 0..t.len() {
        if let Ok(r) = shift_day(&doc, at, 1) {
            let out = apply_splices(t, &r.splices);
            assert!(r.caret <= out.len() && out.is_char_boundary(r.caret), "at {at}: caret {} in {out:?}", r.caret);
        }
    }
    let r = shift_day(&doc, 24, 1).expect("shift");
    let out = apply_splices(t, &r.splices);
    assert!(r.caret <= out.len() && out.is_char_boundary(r.caret), "caret {} in {out:?}", r.caret);
}
