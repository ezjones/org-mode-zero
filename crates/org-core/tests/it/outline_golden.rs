use org_core::*;

/// Cases where our ops differ from Emacs 30.2 (Task 2b fixes them). A listed case that matches fails too.
const KNOWN_DIFFS: &[&str] = &[];

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

/// Every golden case: (name, before, cmd, expected), expected = Ok(after) or Err(message).
fn cases() -> Vec<(String, String, String, Result<String, String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/outline");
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
            (n.clone(), rd("before.org").unwrap(), rd("cmd").unwrap(), want)
        })
        .collect()
}

/// Run one `.cmd` on `before` with our ops, as the app's commands will call them.
fn run_outline_golden(before: &str, cmd: &str) -> Result<String, String> {
    let (target, op) = cmd.trim_end().split_once(" op=").expect("cmd: `<heading|line>=N op=OP`");
    let (kind, n) = target.split_once('=').unwrap();
    let n: usize = n.parse().unwrap();
    let d = doc(before);
    let o = &d.outline;
    let (idx, caret) = match kind {
        "heading" => (n, o.headlines[n].line_start),
        "line" => {
            let at = before.split_inclusive('\n').take(n - 1).map(str::len).sum();
            (0, at)
        }
        k => panic!("bad kind {k}"),
    };
    let err = |e: OpError| Err(format!("{e:?}"));
    let splices = |r: Result<OpResult, OpError>| r.map(|r| r.splices);
    let res: Result<Vec<Splice>, OpError> = match op {
        "promote" => splices(promote(&d, caret)),
        "demote" => splices(demote(&d, caret)),
        "promote-subtree" => splices(promote_subtree(&d, caret)),
        "demote-subtree" => splices(demote_subtree(&d, caret)),
        "up" => match o.headlines[idx].prev_sibling {
            Some(p) => move_to(&d, idx, Dest::Before(p)).map(|m| m.op.splices),
            None => Err(OpError::NoSibling),
        },
        "down" => match o.headlines[idx].next_sibling {
            Some(p) => move_to(&d, idx, Dest::After(p)).map(|m| m.op.splices),
            None => Err(OpError::NoSibling),
        },
        "insert-heading" => Ok(insert_heading(&d, caret).splices),
        "insert-todo-heading" => splices(insert_todo_heading(&d, caret)),
        "refile-top" => move_to(&d, idx, Dest::FileTop).map(|m| m.op.splices),
        r => match r.strip_prefix("refile:") {
            Some(m) => move_to(&d, idx, Dest::Into(m.parse().unwrap())).map(|m| m.op.splices),
            None => panic!("bad op {r}"),
        },
    };
    match res {
        Ok(sp) => Ok(apply_splices(before, &sp)),
        Err(e) => err(e),
    }
}

#[test]
fn outline_goldens_match_emacs() {
    let all = cases();
    assert!(all.len() >= 24, "only {} cases", all.len());
    let mut bad = Vec::new();
    let mut stale = Vec::new();
    for (name, before, cmd, want) in &all {
        let got = run_outline_golden(before, cmd);
        let same = match (&got, want) {
            (Ok(g), Ok(w)) => g == w,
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
    assert!(bad.is_empty(), "cases differ from Emacs:\n{}", bad.join("\n"));
    assert!(stale.is_empty(), "KNOWN_DIFFS entries now match Emacs, remove: {stale:?}");
}
