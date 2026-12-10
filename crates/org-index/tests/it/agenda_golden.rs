//! The agenda engine against Emacs 30.2's `org-agenda` (goldens made by `tools/org-golden-agenda.sh`, committed;
//! the gate never needs Emacs). Today is pinned to 2026-11-21 (Saturday), weeks start on Monday.
use org_core::{Date, Defaults};
use org_index::*;
use std::path::{Path, PathBuf};

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };

fn parse_date(s: &str) -> Date {
    let p: Vec<&str> = s.trim().split('-').collect();
    Date { year: p[0].parse().unwrap(), month: p[1].parse().unwrap(), day: p[2].parse().unwrap() }
}

fn fmt_time(t: (u8, u8)) -> String {
    format!("{}:{:02}", t.0, t.1)
}

/// The Emacs `type` property for a row (see the header of `tools/org-golden-agenda.sh`).
fn raw_kind(r: &AgendaRow, date: Date) -> &'static str {
    match r.kind {
        RowKind::Timestamp if r.lead.starts_with('(') => "block",
        RowKind::Timestamp => "timestamp",
        RowKind::Scheduled => "scheduled",
        RowKind::Deadline => "deadline",
        RowKind::Upcoming => "upcoming-deadline",
        RowKind::Overdue if r.lead.contains("ago") => "deadline",
        RowKind::Overdue => "past-scheduled",
        RowKind::Done if r.lead.starts_with("Deadline") => "deadline",
        RowKind::Done if date < TODAY => "past-scheduled",
        RowKind::Done => "scheduled",
    }
}

fn flatten(days: &[AgendaDay]) -> Vec<String> {
    let mut out = Vec::new();
    for d in days {
        for r in &d.rows {
            let time = match (r.time, r.end_time) {
                (Some(a), Some(b)) => format!("{}-{}", fmt_time(a), fmt_time(b)),
                (Some(a), None) => fmt_time(a),
                _ => String::new(),
            };
            out.push(format!(
                "{:04}-{:02}-{:02}\t{}\t{}\t{}\t{}\t{}",
                d.date.year,
                d.date.month,
                d.date.day,
                raw_kind(r, d.date),
                r.lead.trim_end(),
                r.keyword.as_deref().unwrap_or(""),
                r.title,
                time
            ));
        }
    }
    out
}

fn run_case(dir: &Path, name: &str) -> Result<(), String> {
    let text = String::from_utf8(std::fs::read(dir.join(format!("{name}.org"))).unwrap()).unwrap();
    let args = std::fs::read_to_string(dir.join(format!("{name}.args"))).unwrap_or_default();
    let (mut span, mut start) = (Span::Week, TODAY);
    for l in args.lines() {
        match l.split_once('=') {
            Some(("span", "day")) => span = Span::Day,
            Some(("span", "week")) => span = Span::Week,
            Some(("span", "fortnight")) => span = Span::Fortnight,
            Some(("span", "month")) => span = Span::Month,
            Some(("span", n)) => span = Span::Days(n.trim().parse().unwrap()),
            Some(("start", s)) => start = parse_date(s),
            _ => {}
        }
    }
    let rel = PathBuf::from(format!("{name}.org"));
    let e = file_entry(&rel, &text, text.len() as u64, (1, 0), &Defaults::default(), true);
    let src = AgendaSource::default().with_file(&e);
    let spec = AgendaSpec { start, span, warning_days: 14, week_start: 0, plain_stamps: true, grid: None };
    let got = flatten(&build_agenda(&src, &FileSet::default(), &spec, TODAY, (14, 3)));
    let want: Vec<String> = std::fs::read_to_string(dir.join(format!("{name}.golden"))).unwrap().lines().map(String::from).collect();
    if got == want {
        return Ok(());
    }
    let mut msg = format!("--- {name}\n");
    for w in want.iter().filter(|w| !got.contains(w)) {
        msg += &format!("  - emacs  {w}\n");
    }
    for g in got.iter().filter(|g| !want.contains(g)) {
        msg += &format!("  + engine {g}\n");
    }
    if want.iter().all(|w| got.contains(w)) && got.iter().all(|g| want.contains(g)) {
        msg += &format!("  same rows, different order or count\n  emacs:\n    {}\n  engine:\n    {}\n", want.join("\n    "), got.join("\n    "));
    }
    Err(msg)
}

#[test]
fn agenda_goldens_match_emacs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/agenda");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".org").map(String::from))
        .collect();
    names.sort();
    assert!(names.len() >= 28, "goldens missing: {names:?}");
    let fails: Vec<String> = names.iter().filter_map(|n| run_case(&dir, n).err()).collect();
    assert!(fails.is_empty(), "{} of {} agenda cases differ from Emacs:\n{}", fails.len(), names.len(), fails.join("\n"));
}
