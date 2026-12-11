use org_core::{Defaults, Document, Startup};
use org_view::{
    classify, inline_objects, DisplayLine, DisplayOptions, Face, InitialFold, Lines, RowKind, Styler, View,
};
use std::rc::Rc;

struct Fx {
    doc: Document,
    lines: Lines,
    view: View,
    styler: Styler,
}

fn fx(text: &str, s: Startup) -> Fx {
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let lines = classify(&doc);
    let view = View::new(&doc, &lines, InitialFold::Startup(s));
    Fx { doc, lines, view, styler: Styler::new() }
}

impl Fx {
    /// Display line of the row whose raw text starts with `prefix`.
    fn row_with(&mut self, prefix: &str, point: Option<usize>) -> Rc<DisplayLine> {
        let i = self
            .view
            .rows()
            .iter()
            .position(|r| {
                let l = &self.lines.lines[r.line];
                self.doc.text[l.start..l.end].starts_with(prefix)
            })
            .unwrap_or_else(|| panic!("no row starting with {prefix:?}"));
        let row = self.view.rows()[i];
        self.styler.line(&self.doc, &self.lines, &row, point)
    }
}

/// Face of the first span covering the first occurrence of `needle` in the display text.
fn face_of(d: &DisplayLine, needle: &str) -> (Face, bool) {
    let at = d.text.find(needle).unwrap_or_else(|| panic!("{needle:?} not in {:?}", d.text));
    let s = d
        .spans
        .iter()
        .find(|s| s.range.start <= at && at < s.range.end)
        .unwrap_or_else(|| panic!("no span at {needle:?} in {:?}", d.text));
    (s.face, s.chip)
}

const LINK: &str = "see [[https://x.org][site]] now\n";

#[test]
fn link_with_description() {
    let mut f = fx(LINK, Startup::ShowAll);
    let d = f.row_with("see", None);
    assert_eq!(d.text, "see site now");
    assert_eq!(face_of(&d, "site").0, Face::Link);
    assert_eq!(d.raw_of(4), 21);
    let objs = inline_objects(&f.doc, 0..LINK.len() - 1);
    let link = objs.iter().find(|o| o.kind == Face::Link).expect("link object");
    let t = link.target.clone().expect("target");
    assert_eq!(&f.doc.text[t], "https://x.org");
}

#[test]
fn link_without_description() {
    let mut f = fx("[[id:abc]]\n", Startup::ShowAll);
    assert_eq!(f.row_with("[[", None).text, "id:abc");
}

#[test]
fn link_revealed_at_point() {
    let mut f = fx(LINK, Startup::ShowAll);
    let p = LINK.find("site").unwrap();
    let d = f.row_with("see", Some(p));
    assert_eq!(d.text, "see [[https://x.org][site]] now");
}

#[test]
fn emphasis_markers_hidden() {
    let mut f = fx("a *b* /c/ =d= ~e~ +f+ _g_\n", Startup::ShowAll);
    let d = f.row_with("a ", None);
    assert_eq!(d.text, "a b c d e f g");
    for (n, face) in [
        ("b", Face::Bold),
        ("c", Face::Italic),
        ("d", Face::Verbatim),
        ("e", Face::Code),
        ("f", Face::Strike),
        ("g", Face::Underline),
    ] {
        assert_eq!(face_of(&d, n).0, face, "{n}");
    }
}

#[test]
fn bare_and_angle_links() {
    let mut f = fx("go https://a.b/c and <https://d.e>\n", Startup::ShowAll);
    let d = f.row_with("go", None);
    assert_eq!(d.text, "go https://a.b/c and https://d.e");
    assert_eq!(face_of(&d, "https://a.b/c").0, Face::Link);
    assert_eq!(face_of(&d, "https://d.e").0, Face::Link);
}

#[test]
fn heading_chips() {
    let mut f = fx("** TODO [#A] Title :x:y:\n", Startup::ShowAll);
    let d = f.row_with("**", None);
    // Keyword, priority and tag chips carry a display-only space at each end.
    assert_eq!(d.text, "**  TODO   [#A]  Title  x   y ");
    assert_eq!(face_of(&d, "**").0, Face::Stars);
    assert_eq!(face_of(&d, "TODO"), (Face::Todo, true));
    assert_eq!(face_of(&d, "[#A]"), (Face::Priority, true));
    let tags = d.text.find("x   y").unwrap();
    assert_eq!(face_of(&d, "x   y"), (Face::Tag, true));
    let y = tags + 4;
    let s = d.spans.iter().find(|s| s.range.start <= y && y < s.range.end).unwrap();
    assert_eq!((s.face, s.chip), (Face::Tag, true));
    assert_eq!(face_of(&d, "Title").0, Face::Heading(2));
}

#[test]
fn done_keyword() {
    let mut f = fx("#+TODO: A | B\n* B t\n", Startup::ShowAll);
    let d = f.row_with("* B", None);
    assert_eq!(face_of(&d, "B").0, Face::Done);
}

#[test]
fn folded_heading_ellipsis() {
    let mut f = fx("* A\nbody\n* B\nbody\n", Startup::Overview);
    let i = f.view.rows().iter().position(|r| r.kind == RowKind::FoldedHeading).expect("folded");
    let row = f.view.rows()[i];
    let d = f.styler.line(&f.doc, &f.lines, &row, None);
    assert!(d.text.ends_with(" …"), "{:?}", d.text);
    let at = d.text.len() - "…".len();
    let s = d.spans.iter().find(|s| s.range.start <= at && at < s.range.end).unwrap();
    assert_eq!(s.face, Face::Ellipsis);
}

#[test]
fn folded_drawer_chip() {
    let text = "* A\n:PROPERTIES:\n:ID: 1\n:X: 2\n:END:\nbody\n";
    let mut f = fx(text, Startup::ShowAll);
    // Close the drawer by cycling at it is not exposed; find a FoldedDrawer row if the view has one.
    let row = f
        .view
        .rows()
        .iter()
        .copied()
        .find(|r| matches!(r.kind, RowKind::FoldedDrawer { entries: 2 }))
        .expect("a folded property drawer row with 2 entries");
    let d = f.styler.line(&f.doc, &f.lines, &row, None);
    assert_eq!(d.text, "PROPERTIES (2)");
    assert_eq!(face_of(&d, "PROPERTIES"), (Face::DrawerName, true));
}

#[test]
fn keyword_line() {
    let mut f = fx("#+TITLE: My day\n", Startup::ShowAll);
    let d = f.row_with("#+TITLE", None);
    assert_eq!(face_of(&d, "#+TITLE:").0, Face::KeywordKey);
    assert_eq!(face_of(&d, "My day").0, Face::Title);
}

#[test]
fn planning_line() {
    let mut f = fx("* A\nSCHEDULED: <2026-01-02 Fri> DEADLINE: <2026-01-03>\n", Startup::ShowAll);
    let d = f.row_with("SCHEDULED", None);
    assert_eq!(face_of(&d, "SCHEDULED:").0, Face::Planning);
    assert_eq!(face_of(&d, "DEADLINE:").0, Face::Planning);
    assert_eq!(face_of(&d, "<2026-01-02 Fri>"), (Face::Timestamp, true));
    assert_eq!(face_of(&d, "<2026-01-03>"), (Face::Timestamp, true));
}

#[test]
fn crlf_line() {
    let text = org_fixtures::edge_cases().into_iter().find(|(n, _)| *n == "crlf").unwrap().1;
    let mut f = fx(&text, Startup::ShowAll);
    let rows: Vec<_> = f.view.rows().to_vec();
    assert!(!rows.is_empty());
    for row in rows {
        let d = f.styler.line(&f.doc, &f.lines, &row, None);
        assert!(!d.text.contains('\r'), "{:?}", d.text);
    }
}

const RENDERED: DisplayOptions = DisplayOptions { hide_stars: true, show_markup: false };
const MARKUP: DisplayOptions = DisplayOptions { hide_stars: false, show_markup: true };

#[test]
fn round_trip_maps() {
    for o in [DisplayOptions::default(), RENDERED, MARKUP] {
        round_trip(o);
    }
}

fn round_trip(o: DisplayOptions) {
    let text = org_fixtures::journal(200_000, 3);
    let mut f = fx(&text, Startup::ShowAll);
    f.styler = Styler::with_options(o);
    let rows: Vec<_> = f.view.rows().to_vec();
    for row in rows {
        let d = f.styler.line(&f.doc, &f.lines, &row, None);
        let line_start = f.lines.lines[row.line].start;
        for &(ds, _rs, len) in &d.segs {
            for k in 0..len {
                let x = ds + k;
                assert_eq!(d.display_of(d.raw_of(x)), x, "line {} d={x}", row.line);
            }
        }
        let end = d.text.len();
        assert_eq!(d.display_of(d.raw_of(end)), end, "line {} end", row.line);
        if let RowKind::FoldedDrawer { .. } = row.kind {
            let shown: usize = d.segs.iter().map(|s| s.2).sum();
            for x in shown..d.text.len() {
                assert_eq!(d.raw_of(x), line_start, "synthetic byte {x}");
            }
        }
    }
}

#[test]
fn inline_never_panics_on_edge_cases() {
    let mut docs: Vec<String> = org_fixtures::edge_cases().into_iter().map(|(_, t)| t).collect();
    for s in ["[[", "*", "[[a][", "=x", "<http"] {
        docs.push(s.to_string());
    }
    for text in docs {
        let mut f = fx(&text, Startup::ShowAll);
        let rows: Vec<_> = f.view.rows().to_vec();
        for row in rows {
            let _ = f.styler.line(&f.doc, &f.lines, &row, None);
            let _ = f.styler.line(&f.doc, &f.lines, &row, Some(0));
        }
        let _ = inline_objects(&f.doc, 0..f.doc.text.len());
    }
}

#[test]
fn rendered_heading_hides_stars() {
    let mut f = fx("** A1 :x:\n", Startup::ShowAll);
    f.styler = Styler::with_options(RENDERED);
    let d = f.row_with("**", Some(100));
    assert!(d.text.starts_with("A1"), "{:?}", d.text);
    assert_eq!(d.raw_of(0), 3);
    assert_eq!(d.display_of(0), 0);
    assert_eq!(d.display_of(3), 0);
    // Stars stay hidden whatever the point is: elsewhere, on the line, at the line end, none.
    for p in [Some(100), Some(0), Some(1), Some(9), Some(10), None, Some(100)] {
        let d = f.row_with("**", p);
        assert!(d.text.starts_with("A1"), "p={p:?} {:?}", d.text);
        assert_eq!(d.raw_of(0), 3, "p={p:?}");
        assert_eq!(d.display_of(1), 0, "p={p:?}");
    }
}

#[test]
fn show_markup_conceals_nothing() {
    let raw = "see [[https://x.org][X]] and *b*";
    let text = format!("{raw}\n");
    let mut f = fx(&text, Startup::ShowAll);
    f.styler = Styler::with_options(MARKUP);
    assert_eq!(f.row_with("see", Some(1000)).text, raw);
    let mut g = fx(&text, Startup::ShowAll);
    assert_eq!(g.row_with("see", Some(1000)).text, "see X and b");
    let mut h = fx("** A :x:y:\n", Startup::ShowAll);
    h.styler = Styler::with_options(MARKUP);
    // nothing is hidden; the tag chip still carries its display-only pads
    assert_eq!(h.row_with("**", Some(1000)).text, "** A  :x:y: ");
}

#[test]
fn link_at_heading_title() {
    let text = "* See [[file:b.org][b]] here\n** Plain\n";
    let mut f = fx(text, Startup::ShowAll);
    let start = text.find("[[").unwrap();
    let end = text.find("]]").unwrap() + 2;
    // Draw the row first: link_at works from the cached chunk objects.
    f.row_with("* See", None);
    let l = f.styler.link_at(&f.doc, &f.lines, start + 3).expect("link in the title");
    assert_eq!(&f.doc.text[l.target.expect("target")], "file:b.org");
    assert!(f.styler.link_at(&f.doc, &f.lines, start).is_some());
    assert!(f.styler.link_at(&f.doc, &f.lines, end - 1).is_some());
    assert!(f.styler.link_at(&f.doc, &f.lines, end).is_none(), "just past ]] is not the link");
    assert!(f.styler.link_at(&f.doc, &f.lines, 0).is_none());
}

fn chip_texts(d: &DisplayLine) -> Vec<&str> {
    d.spans.iter().filter(|s| s.chip).map(|s| &d.text[s.range.clone()]).collect()
}

#[test]
fn heading_chips_are_padded_in_display_text() {
    let mut f = fx("** DONE [#B] Pick a spot :home:garden:\n   CLOSED: [2026-01-02 Fri]\n", Startup::ShowAll);
    let d = f.row_with("** DONE", None);
    assert_eq!(chip_texts(&d), [" DONE ", " [#B] ", " home ", " garden "]);
    let p = f.row_with("   CLOSED", None);
    assert!(chip_texts(&p).iter().all(|t| !t.starts_with(' ') && !t.ends_with(' ')), "{:?}", chip_texts(&p));
}

#[test]
fn padded_keyword_edges_round_trip() {
    let mut f = fx("* TODO Pick\n", Startup::ShowAll);
    let d = f.row_with("* TODO", None);
    let (ks, ke) = (2, 6);
    assert_eq!(d.raw_of(d.display_of(ks)), ks);
    assert_eq!(d.raw_of(d.display_of(ke)), ke);
    assert_eq!(&d.text[d.display_of(ks)..d.display_of(ks) + 4], "TODO");
    // The pads map to the raw byte beside them.
    let lead = d.text.find(" TODO").unwrap();
    assert_eq!(d.raw_of(lead), ks);
    assert_eq!(d.raw_of(lead + 5), ke);
}
