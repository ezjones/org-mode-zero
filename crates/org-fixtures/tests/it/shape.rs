fn case(name: &str) -> String {
    org_fixtures::edge_cases()
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .1
}

#[test]
fn journal_is_deterministic_and_sized() {
    let a = org_fixtures::journal(3_500_000, 7);
    assert_eq!(a, org_fixtures::journal(3_500_000, 7));
    assert!((3_400_000..3_700_000).contains(&a.len()));
}

#[test]
fn journal_has_dia_shape() {
    let j = org_fixtures::journal(3_500_000, 7);
    let count = |stars: &str| {
        j.lines()
            .filter(|l| l.starts_with(stars) && l[stars.len()..].starts_with(' '))
            .count()
    };
    assert!(
        count("*") >= 14
            && count("**") >= 700
            && count("***") >= 600
            && count("****") >= 600
            && count("*****") >= 20
    );
    assert!(j.contains(":PROPERTIES:") && j.contains(":ID:") && j.contains("[[id:"));
    assert!(j.contains("#+begin_src") && j.contains("| ") && j.contains(":important:"));
    assert!(j.contains('é') && j.contains('ñ'));
}

#[test]
fn edge_cases_cover_review_focus() {
    let names: Vec<_> = org_fixtures::edge_cases().into_iter().map(|(n, _)| n).collect();
    for n in [
        "crlf", "bom", "no-final-newline", "lookalikes", "deep", "custom-todo", "empty",
        "preamble-only",
    ] {
        assert!(names.contains(&n), "missing {n}");
    }
}

#[test]
fn edge_case_contents() {
    let crlf = case("crlf");
    assert!(crlf.contains("\r\n") && !crlf.replace("\r\n", "").contains('\n'));
    assert!(crlf.lines().any(|l| l.starts_with('*') && l.ends_with(':')));
    assert!(case("bom").starts_with("\u{FEFF}* "));
    let nf = case("no-final-newline");
    assert!(!nf.ends_with('\n') && nf.contains('\n'));
    let l = case("lookalikes");
    for s in ["*bold* text\n", "\n***\n", "\n * indented\n", "\n*\tTab\n", ",* escaped"] {
        assert!(format!("\n{l}").contains(s), "missing {s:?}");
    }
    let deep = case("deep");
    for n in 1..=40 {
        assert!(deep.contains(&format!("\n{} h{n}\n", "*".repeat(n))) || deep.starts_with(&format!("{} h{n}\n", "*".repeat(n))));
    }
    let t = case("custom-todo");
    assert!(t.contains("#+TODO: NEXT WAIT(w@) | DONE(d) CANCELLED\n") && t.contains("#+TODO: BUG | FIXED"));
    assert_eq!(case("empty"), "");
    let p = case("preamble-only");
    assert!(!p.is_empty() && !p.lines().any(|l| l.starts_with("* ")));
}
