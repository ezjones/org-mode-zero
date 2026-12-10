use org_core::*;

/// Cases where our op differs from Emacs 30.2. A listed case that matches fails too.
const KNOWN_DIFFS: &[&str] = &[
    // Emacs ignores a drawer that follows blank lines and adds a second one at the top; our parser
    // (`parse_file_drawer`) counts it as the file drawer, so we edit it in place.
    "set_blank_lines_then_drawer",
];

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

type Changes = Vec<(String, Option<String>)>;

/// Every golden case: (name, before, changes, expected after).
fn cases() -> Vec<(String, String, Changes, Result<String, String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/property");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().unwrap().strip_suffix(".before.org").map(str::to_string))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let rd = |ext: &str| std::fs::read(dir.join(format!("{n}.{ext}"))).ok().map(|b| String::from_utf8(b).unwrap());
            let want = match (rd("after.org"), rd("error")) {
                (Some(a), None) => Ok(a),
                (None, Some(e)) => Err(e),
                _ => panic!("case {n} needs exactly one of .after.org and .error"),
            };
            let changes = rd("cmd")
                .unwrap()
                .lines()
                .map(|l| match l.split_once(' ').unwrap() {
                    ("set", rest) => {
                        let (k, v) = rest.split_once(' ').unwrap();
                        (k.to_string(), Some(v.to_string()))
                    }
                    ("delete", k) => (k.to_string(), None),
                    _ => panic!("bad cmd line {l}"),
                })
                .collect();
            (n.clone(), rd("before.org").unwrap(), changes, want)
        })
        .collect()
}

fn run(before: &str, changes: &Changes) -> Result<String, PropertyError> {
    let ch: Vec<(&str, Option<&str>)> = changes.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
    let sp = update_file_properties(&doc(before), &ch)?;
    Ok(apply_splices(before, &sp))
}

#[test]
fn property_goldens_match_emacs() {
    let all = cases();
    assert!(all.len() >= 16, "only {} cases", all.len());
    let mut bad = Vec::new();
    let mut stale = Vec::new();
    for (name, before, changes, want) in &all {
        let want = want.as_ref().expect("property goldens are all successes");
        let got = run(before, changes).unwrap();
        let same = &got == want;
        let known = KNOWN_DIFFS.contains(&name.as_str());
        if !same && !known {
            bad.push(format!("{name}: ours {got:?}, emacs {want:?}"));
        }
        if same && known {
            stale.push(name.clone());
        }
    }
    for k in KNOWN_DIFFS {
        assert!(all.iter().any(|c| c.0 == *k), "KNOWN_DIFFS names unknown case {k}");
    }
    assert!(bad.is_empty(), "cases differ from Emacs:\n{}", bad.join("\n"));
    assert!(stale.is_empty(), "KNOWN_DIFFS entries now match Emacs, remove: {stale:?}");
}

#[test]
fn reparse_sees_values() {
    for (name, before, changes, want) in &cases() {
        // `:ICON+:` appends to the value on lookup, so the value is not just the one set.
        if name == "set_plus_line" {
            continue;
        }
        for after in [want.as_ref().unwrap().clone(), run(before, changes).unwrap()] {
            let d = doc(&after);
            let mut expect: std::collections::HashMap<&str, Option<&str>> = Default::default();
            for (k, v) in changes {
                expect.insert(k.as_str(), v.as_deref());
            }
            for (k, v) in expect {
                assert_eq!(d.property(None, k), v, "{name}: {k}");
            }
        }
    }
}

#[test]
fn heading_first_line_gets_file_drawer() {
    let d = doc("* H\n");
    let out = apply_splices("* H\n", &set_file_property(&d, "ICON", "scroll").unwrap());
    assert_eq!(out, ":PROPERTIES:\n:ICON:     scroll\n:END:\n* H\n");
    assert!(doc(&out).outline.file_properties.is_some());
}

#[test]
fn unclosed_drawer_left_alone() {
    let t = ":PROPERTIES:\n:ICON: x\n* H\n";
    let sp = set_file_property(&doc(t), "ICON", "y").unwrap();
    let out = apply_splices(t, &sp);
    assert_eq!(out, format!(":PROPERTIES:\n:ICON:     y\n:END:\n{t}"));
}

#[test]
fn bom_crlf_only_drawer_bytes() {
    let t = "\u{feff}#+TITLE: T\r\n* H\r\n";
    let out = apply_splices(t, &set_file_property(&doc(t), "COLOR", "red").unwrap());
    assert_eq!(out, "\u{feff}:PROPERTIES:\r\n:COLOR:    red\r\n:END:\r\n#+TITLE: T\r\n* H\r\n");
}

#[test]
fn bad_key_refused() {
    let d = doc("* H\n");
    for k in ["", "A B", "A:B", "ICON+"] {
        assert_eq!(set_file_property(&d, k, "x"), Err(PropertyError::BadKey), "{k:?}");
        assert_eq!(remove_file_property(&d, k), Err(PropertyError::BadKey), "{k:?}"); // gate: allowed
    }
}

#[test]
fn multiline_value_refused() {
    let d = doc("* H\n");
    for v in ["a\nb", "a\rb", "  "] {
        assert_eq!(set_file_property(&d, "ICON", v), Err(PropertyError::BadValue), "{v:?}");
    }
}

#[test]
fn same_value_is_no_op() {
    let d = doc(":PROPERTIES:\n:ICON: scroll\n:END:\n* H\n");
    assert_eq!(set_file_property(&d, "ICON", "scroll"), Ok(vec![]));
    assert_eq!(set_file_property(&d, "icon", " scroll "), Ok(vec![]));
}

#[test]
fn remove_missing_is_no_op() {
    assert_eq!(remove_file_property(&doc("* H\n"), "ICON"), Ok(vec![])); // gate: allowed
    assert_eq!(remove_file_property(&doc(":PROPERTIES:\n:ID: a\n:END:\n"), "ICON"), Ok(vec![])); // gate: allowed
}

#[test]
fn bad_change_in_list_computes_nothing() {
    let d = doc("* H\n");
    assert_eq!(update_file_properties(&d, &[("ICON", Some("a")), ("B D", Some("x"))]), Err(PropertyError::BadKey));
}

#[test]
fn set_then_remove_same_key_in_one_call() {
    let t = "* H\n";
    let sp = update_file_properties(&doc(t), &[("ICON", Some("a")), ("ICON", None)]).unwrap();
    assert_eq!(apply_splices(t, &sp), t);
}
