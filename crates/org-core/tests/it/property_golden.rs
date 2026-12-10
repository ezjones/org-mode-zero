use org_core::*;
use std::path::Path;

/// Cases where our op differs from Emacs 30.2. A listed case that matches fails too.
const KNOWN_DIFFS: &[&str] = &[];

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

type Changes = Vec<(String, Option<String>)>;

/// (name, before, heading idx, changes, expected after).
fn cases() -> Vec<(String, String, usize, Changes, Result<String, String>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/heading_property");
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
            let cmd = rd("cmd").unwrap();
            let mut lines = cmd.lines().peekable();
            let heading: usize = match lines.peek().and_then(|l| l.strip_prefix("heading ")) {
                Some(h) => {
                    let h = h.parse().unwrap();
                    lines.next();
                    h
                }
                None => panic!("case {n} has no heading line"),
            };
            let changes = lines
                .map(|l| match l.split_once(' ').unwrap() {
                    ("set", rest) => {
                        let (k, v) = rest.split_once(' ').unwrap();
                        (k.to_string(), Some(v.to_string()))
                    }
                    ("delete", k) => (k.to_string(), None),
                    _ => panic!("bad cmd line {l}"),
                })
                .collect();
            (n.clone(), rd("before.org").unwrap(), heading - 1, changes, want)
        })
        .collect()
}

fn run(before: &str, idx: usize, changes: &Changes) -> Result<String, OpError> {
    let ch: Vec<(&str, Option<&str>)> = changes.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
    let r = update_properties(&doc(before), idx, &ch)?;
    Ok(apply_splices(before, &r.splices))
}

#[test]
fn properties_match_emacs() {
    let all = cases();
    assert!(all.len() >= 20, "only {} cases", all.len());
    let mut bad = Vec::new();
    for (name, before, idx, changes, want) in &all {
        let got = run(before, *idx, changes);
        // Every golden is an `.after.org`; "delete missing" is the unchanged text (a no-op here).
        let ok = match want {
            Ok(a) => got.as_ref().ok() == Some(a),
            Err(_) => got.is_err(),
        };
        let known = KNOWN_DIFFS.contains(&name.as_str());
        if ok == known {
            bad.push(format!("{name}: {} (known diff: {known})\n got  {got:?}\n want {want:?}", if ok { "matches" } else { "differs" }));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn known_diffs_name_real_cases() {
    let names: Vec<String> = cases().into_iter().map(|c| c.0).collect();
    for k in KNOWN_DIFFS {
        assert!(names.iter().any(|n| n == k), "{k} is not a case");
    }
}
