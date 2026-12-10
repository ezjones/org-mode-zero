use org_core::*;

/// Cases where our ops differ from Emacs 30.2, each with the reason. A listed case that matches fails too.
const KNOWN_DIFFS: &[&str] = &[];

/// Ops that run against the goldens. `todo:` stands for every `todo:<KW>`. Tasks 2b, 2c, 3 and 4 add
/// their op names here and their arms to `run_list_golden`; Task 4 asserts that no case is skipped.
const ENABLED_OPS: &[&str] = &[
    "todo:",
    "insert-item",
    "insert-item-checkbox",
    "cycle-bullet",
    "indent",
    "outdent",
    "indent-subtree",
    "outdent-subtree",
    "move-up",
    "move-down",
    "ctrl-c-ctrl-c",
    "toggle-checkbox",
    "toggle-checkbox-add",
];

/// The goldens' fixed "now": 2026-11-21 Sat 10:00.
const NOW: Stamp = Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 10, minute: 0 };

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

/// Every golden case: (name, before, cmd, expected), expected = Ok((after, point)) or Err(message).
#[allow(clippy::type_complexity)]
fn cases() -> Vec<(String, String, String, Result<(String, usize), String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/list");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().unwrap().strip_suffix(".before.org").map(str::to_string))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let rd = |ext: &str| std::fs::read(dir.join(format!("{n}.{ext}"))).ok().map(|b| String::from_utf8(b).unwrap());
            let want = match (rd("after.org"), rd("after.point"), rd("error")) {
                (Some(a), Some(p), None) => Ok((a, p.trim_end().strip_prefix("point=").unwrap().parse().unwrap())),
                (None, None, Some(e)) => Err(e),
                _ => panic!("case {n} needs .after.org with .after.point, or .error"),
            };
            (n.clone(), rd("before.org").unwrap(), rd("cmd").unwrap(), want)
        })
        .collect()
}

/// `line=L col=C op=OP` to (byte offset of the caret, op). `col` counts characters from 0.
fn parse_cmd(before: &str, cmd: &str) -> (usize, String) {
    let f: Vec<&str> = cmd.trim_end().split(' ').collect();
    let line: usize = f[0].strip_prefix("line=").unwrap().parse().unwrap();
    let col: usize = f[1].strip_prefix("col=").unwrap().parse().unwrap();
    let op = f[2].strip_prefix("op=").unwrap().to_string();
    let start: usize = before.split_inclusive('\n').take(line - 1).map(str::len).sum();
    let bom = usize::from(line == 1 && before.starts_with('\u{feff}'));
    let at: usize = before[start..].chars().skip(bom).take(col).map(char::len_utf8).sum();
    (start + at, op)
}

fn enabled(op: &str) -> bool {
    let key = if op.starts_with("todo:") { "todo:" } else { op };
    ENABLED_OPS.contains(&key)
}

/// Run one case with our ops. Ok((text, caret)); the caret is None where the op's caret is not
/// Emacs's point (plan 4's `set_todo` puts it on the heading).
fn run_list_golden(before: &str, caret: usize, op: &str) -> Result<(String, Option<usize>), String> {
    let d = doc(before);
    let res: Result<(Vec<Splice>, Option<usize>), OpError> = match op {
        o if o.starts_with("todo:") => todo_arm(&d, caret, &o[5..]).map(|s| (s, None)),
        "insert-item" => insert_item(&d, caret, false).map(|r| (r.splices, Some(r.caret))),
        "insert-item-checkbox" => insert_item(&d, caret, true).map(|r| (r.splices, Some(r.caret))),
        "cycle-bullet" => cycle_bullet(&d, caret).map(|r| (r.splices, Some(r.caret))),
        "indent" => indent_item(&d, caret, false, false).map(|r| (r.splices, Some(r.caret))),
        "outdent" => indent_item(&d, caret, false, true).map(|r| (r.splices, Some(r.caret))),
        "indent-subtree" => indent_item(&d, caret, true, false).map(|r| (r.splices, Some(r.caret))),
        "outdent-subtree" => indent_item(&d, caret, true, true).map(|r| (r.splices, Some(r.caret))),
        "move-up" => move_item(&d, caret, false).map(|r| (r.splices, Some(r.caret))),
        "move-down" => move_item(&d, caret, true).map(|r| (r.splices, Some(r.caret))),
        "ctrl-c-ctrl-c" => toggle_checkbox(&d, caret).map(|r| (r.splices, Some(r.caret))),
        "toggle-checkbox" => toggle_checkbox_item(&d, caret, false).map(|r| (r.splices, Some(r.caret))),
        "toggle-checkbox-add" => toggle_checkbox_item(&d, caret, true).map(|r| (r.splices, Some(r.caret))),
        o => panic!("op {o} is not enabled"),
    };
    match res {
        Ok((sp, c)) => Ok((apply_splices(before, &sp), c)),
        Err(e) => Err(format!("{e:?}")),
    }
}

/// `org-todo` to keyword `kw` on the heading holding the caret.
fn todo_arm(d: &Document, caret: usize, kw: &str) -> Result<Vec<Splice>, OpError> {
    let idx = d.outline.headlines.iter().rposition(|h| h.line_start <= caret).ok_or(OpError::NotOnHeading)?;
    let how = TodoHow::To(Some(kw.to_string()));
    set_todo(d, idx, Some(kw), &how, &NOW, None).map(|r| r.splices)
}

#[test]
fn list_goldens_match_emacs() {
    let all = cases();
    assert!(all.len() >= 40, "only {} cases", all.len());
    let (mut bad, mut stale, mut skipped, mut ran) = (Vec::new(), Vec::new(), 0, 0);
    for (name, before, cmd, want) in &all {
        let (caret, op) = parse_cmd(before, cmd);
        if !enabled(&op) {
            skipped += 1;
            continue;
        }
        ran += 1;
        let got = run_list_golden(before, caret, &op);
        let same = match (&got, want) {
            (Ok((g, gp)), Ok((w, wp))) => g == w && gp.map_or(true, |p| p == *wp),
            (Err(_), Err(_)) => true,
            _ => false,
        };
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
    eprintln!("list goldens: {ran} ran, {skipped} skipped (op not enabled yet)");
    assert!(ran >= 1, "no case ran");
    assert_eq!(skipped, 0, "every list golden case must run");
    assert!(bad.is_empty(), "cases differ from Emacs:\n{}", bad.join("\n"));
    assert!(stale.is_empty(), "KNOWN_DIFFS entries now match Emacs, remove: {stale:?}");
}
