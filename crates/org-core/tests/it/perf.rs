#[test]
#[ignore]
fn parse_journal_within_budget() {
    let j = org_fixtures::journal(3_500_000, 7);
    let mut ms: Vec<f64> = (0..20)
        .map(|_| {
            let t = std::time::Instant::now();
            std::hint::black_box(org_core::Document::parse(j.clone(), &Default::default()));
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    eprintln!("parse median {:.2} ms (includes the clone and drop)", ms[10]);
    assert!(ms[10] < 20.0, "median {:.2} ms over budget 20 ms", ms[10]);
}

fn edit_median(label: &str, budget_ms: f64, at: impl Fn(&str) -> usize, insert: &str) {
    let base = org_core::Document::parse(org_fixtures::journal(3_500_000, 7), &Default::default());
    let at = at(&base.text);
    let splice = [org_core::Splice { from: at, to: at, insert: insert.to_string() }];
    let d = Default::default();
    let mut ms: Vec<f64> = (0..50)
        .map(|_| {
            let mut doc = base.clone();
            let t = std::time::Instant::now();
            std::hint::black_box(doc.edit(&splice, &d));
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    eprintln!("{label} median {:.3} ms", ms[25]);
    assert!(ms[25] < budget_ms, "{label}: median {:.3} ms over budget {budget_ms} ms", ms[25]);
}

/// Start of a body line (not a headline, not blank) at or after `from`.
fn body_line(text: &str, from: usize) -> usize {
    let mut p = text[from..].find('\n').map_or(from, |i| from + i + 1);
    while text[p..].starts_with(['*', '\n', ':', '#']) {
        p = text[p..].find('\n').map_or(p, |i| p + i + 1);
    }
    p
}

#[test]
#[ignore]
fn edit_body_char_budget() {
    edit_median("edit body char", 2.0, |t| body_line(t, t.len() / 2) + 1, "x");
}

#[test]
#[ignore]
fn edit_enter_budget() {
    edit_median("edit enter", 3.0, |t| body_line(t, t.len() / 2) + 1, "\n");
}

#[test]
#[ignore]
fn edit_at_start_budget() {
    edit_median("edit at start", 4.0, |t| body_line(t, t.find("\n* ").unwrap() + 1) + 1, "x");
}

#[test]
#[ignore]
fn edit_new_heading_budget() {
    edit_median("edit new heading", 4.0, |t| body_line(t, t.len() / 2), "* ");
}
