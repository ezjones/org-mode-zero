//! Emacs 30.2 goldens for timestamps, typed dates, planning and priorities (`tools/org-golden-date.sh`).
//! Later tasks enable one op family at a time in `ENABLED_OPS` and add its arm to `run_date_golden`.

use org_core::*;

/// Cases where our ops differ from Emacs 30.2, each with the reason. A listed case that matches fails too.
///
/// The three `prio-*-none` cases: Emacs ran in batch, where `last-command` equals `this-command`, so Org's
/// "repeated command" branch ran (up from none gives the lowest, down the highest). A first press, which
/// `priority_step` does (the plan's "sets the default first"), gives the default `B`; the second press
/// from none after a wrap needs the last command, which a pure op does not have.
const KNOWN_DIFFS: &[&str] = &["prio-up-none", "prio-down-none", "prio-custom-up-none"];

/// Ops that run against the goldens. `shift:`, `read-date:`, `insert-ts-inactive:`, `schedule:`, `deadline:` and
/// `priority:` stand for every `<op>:<arg>`.
const ENABLED_OPS: &[&str] = &[
    "shift",
    "read-date",
    "insert-ts",
    "insert-ts-inactive",
    "schedule",
    "deadline",
    "unschedule",
    "priority-up",
    "priority-down",
    "priority",
];

/// Every golden case: (name, before, cmd, expected), expected = Ok((after, point)) or Err(message).
#[allow(clippy::type_complexity)]
fn cases() -> Vec<(String, String, String, Result<(String, usize), String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/date");
    let mut names: Vec<String> = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let f = e.unwrap().file_name().into_string().unwrap();
        // Every entry belongs to a case that has a .cmd and a .before.org.
        let stem = [
            "before.org",
            "cmd",
            "after.org",
            "after.point",
            "error",
            "answer",
        ]
        .iter()
        .find_map(|ext| f.strip_suffix(&format!(".{ext}")))
        .unwrap_or_else(|| panic!("unexpected file {f} in golden/date"));
        assert!(dir.join(format!("{stem}.cmd")).exists(), "{f} has no .cmd");
        if let Some(n) = f.strip_suffix(".cmd") {
            names.push(n.to_string());
        }
    }
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let rd = |ext: &str| {
                std::fs::read(dir.join(format!("{n}.{ext}")))
                    .ok()
                    .map(|b| String::from_utf8(b).unwrap())
            };
            let want = match (rd("after.org"), rd("after.point"), rd("error")) {
                (Some(a), Some(p), None) => Ok((
                    a,
                    p.trim_end()
                        .strip_prefix("point=")
                        .unwrap()
                        .parse()
                        .unwrap(),
                )),
                (None, None, Some(e)) => Err(e),
                _ => panic!("case {n} needs .after.org with .after.point, or .error"),
            };
            (
                n.clone(),
                rd("before.org").unwrap_or_else(|| panic!("case {n} has no .before.org")),
                rd("cmd").unwrap(),
                want,
            )
        })
        .collect()
}

/// The op name of `line=L col=C op=OP[:ARG]`; ARG may hold spaces.
fn op_name(cmd: &str) -> &str {
    let op = &cmd.trim_end()[cmd.find("op=").expect("cmd has op=") + 3..];
    op.split(':').next().unwrap()
}

fn enabled(op: &str) -> bool {
    ENABLED_OPS.contains(&op)
}

#[test]
fn no_date_case_skipped() {
    let skipped: Vec<String> = cases()
        .into_iter()
        .filter(|c| !enabled(op_name(&c.2)))
        .map(|c| c.0)
        .collect();
    assert!(skipped.is_empty(), "date goldens not run: {skipped:?}");
}

#[test]
fn date_goldens_match_emacs() {
    let all = cases();
    assert!(all.len() >= 40, "only {} cases", all.len());
    let (mut bad, mut stale, mut skipped) = (Vec::new(), Vec::new(), 0);
    for (name, before, cmd, want) in &all {
        let op = op_name(cmd);
        if !enabled(op) {
            skipped += 1;
            continue;
        }
        // Each enabling task adds its `match` arm here, computes ours and compares it with `_want`
        // (collecting failures into `bad`, and `stale` for a KNOWN_DIFFS entry that now matches).
        let (caret, full_op) = parse_cmd(before, cmd);
        let got = match op {
            "shift" => run_shift(before, caret, full_op.strip_prefix("shift:").unwrap()),
            "read-date" => run_insert(
                before,
                caret,
                full_op.strip_prefix("read-date:").unwrap(),
                true,
                answer_of(name),
            ),
            "insert-ts" => run_insert(before, caret, "", true, None),
            "insert-ts-inactive" => run_insert(
                before,
                caret,
                full_op.strip_prefix("insert-ts-inactive:").unwrap(),
                false,
                None,
            ),
            "schedule" => run_plan(
                before,
                caret,
                PlanKind::Scheduled,
                Some(full_op.strip_prefix("schedule:").unwrap()),
            ),
            "deadline" => run_plan(
                before,
                caret,
                PlanKind::Deadline,
                Some(full_op.strip_prefix("deadline:").unwrap()),
            ),
            "unschedule" => run_plan(before, caret, PlanKind::Scheduled, None),
            "priority-up" => run_prio(before, caret, Prio::Step(true)),
            "priority-down" => run_prio(before, caret, Prio::Step(false)),
            "priority" => run_prio(
                before,
                caret,
                Prio::Set(match full_op.strip_prefix("priority:").unwrap() {
                    "space" => ' ',
                    a => a.chars().next().unwrap(),
                }),
            ),
            o => panic!("case {name}: op {o} is enabled but has no arm"),
        };
        let same = match (&got, want) {
            (Ok((g, gp)), Ok((w, wp))) => g == w && gp == wp,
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
        assert!(
            all.iter().any(|c| c.0 == *k),
            "KNOWN_DIFFS names unknown case {k}"
        );
    }
    eprintln!(
        "date goldens: {} ran, {skipped} skipped (op not enabled yet)",
        all.len() - skipped
    );
    assert!(
        bad.is_empty(),
        "cases differ from Emacs:\n{}",
        bad.join("\n")
    );
    assert!(
        stale.is_empty(),
        "KNOWN_DIFFS entries now match Emacs, remove: {stale:?}"
    );
}

/// `line=L col=C op=OP` to (byte offset of the caret, `OP`). `col` counts characters from 0, after a BOM.
fn parse_cmd(before: &str, cmd: &str) -> (usize, String) {
    let f: Vec<&str> = cmd.trim_end().splitn(3, ' ').collect();
    let line: usize = f[0].strip_prefix("line=").unwrap().parse().unwrap();
    let col: usize = f[1].strip_prefix("col=").unwrap().parse().unwrap();
    let op = f[2].strip_prefix("op=").unwrap().to_string();
    let start: usize = before
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let bom = usize::from(line == 1 && before.starts_with('\u{feff}'));
    let at: usize = before[start..]
        .chars()
        .skip(bom)
        .take(col)
        .map(char::len_utf8)
        .sum();
    (start + at + if bom == 1 { 3 } else { 0 }, op)
}

/// `org-shiftup` and friends on a timestamp: up and down change the field, left and right the day.
fn run_shift(before: &str, caret: usize, dir: &str) -> Result<(String, usize), String> {
    let d = Document::parse(before.to_string(), &Defaults::default());
    let r = match dir {
        "up" => change_field(&d, caret, 1),
        "down" => change_field(&d, caret, -1),
        "left" => shift_day(&d, caret, -1),
        "right" => shift_day(&d, caret, 1),
        o => panic!("shift:{o}"),
    };
    r.map(|r| (apply_splices(before, &r.splices), r.caret))
        .map_err(|e| format!("{e:?}"))
}

/// The fixed "now" of the goldens: 2026-11-21 Sat 10:00.
const NOW: Stamp = Stamp {
    year: 2026,
    month: 11,
    day: 21,
    weekday: 5,
    hour: 10,
    minute: 0,
};

/// The `answer=` line of a read-date case, if it has one.
fn answer_of(name: &str) -> Option<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/date");
    let a = std::fs::read_to_string(dir.join(format!("{name}.answer"))).ok()?;
    Some(a.trim_end().strip_prefix("answer=").unwrap().to_string())
}

/// `org-time-stamp` (`org-time-stamp-inactive`) with `input` fed to the prompt: the stamp under the caret is the default.
/// A `want_answer` is the date `org-read-date` returned; a different one is reported as an error.
fn run_insert(
    before: &str,
    caret: usize,
    input: &str,
    active: bool,
    want_answer: Option<String>,
) -> Result<(String, usize), String> {
    let d = Document::parse(before.to_string(), &Defaults::default());
    let default = timestamp_at(&d, caret);
    let ans = parse_date(input, NOW, default.as_ref()).map_err(|e| e.message())?;
    if let Some(w) = want_answer {
        let got = format!("{:04}-{:02}-{:02}", ans.date.0, ans.date.1, ans.date.2);
        if got != w {
            return Err(format!("answer {got}, emacs {w}"));
        }
    }
    let r = insert_timestamp(&d, caret, &ans, active);
    Ok((apply_splices(before, &r.splices), r.caret))
}

/// `org-schedule` / `org-deadline` with `input` at the prompt (None: `org-schedule` with `C-u`, remove).
fn run_plan(
    before: &str,
    caret: usize,
    kind: PlanKind,
    input: Option<&str>,
) -> Result<(String, usize), String> {
    let d = Document::parse(before.to_string(), &Defaults::default());
    let ans = match input {
        Some(i) => Some(parse_date(i, NOW, None).map_err(|e| e.message())?),
        None => None,
    };
    let h = heading_index_at(&d.outline, caret);
    let r = set_planning(&d, h, caret, kind, ans.as_ref()).map_err(|e| e.message().to_string())?;
    Ok((apply_splices(before, &r.splices), r.caret))
}

enum Prio {
    Step(bool),
    Set(char),
}

/// `org-shiftup`/`org-shiftdown` on a heading, or `org-priority` with a letter (`' '` removes). The
/// caret of the case is carried through the splices (an insert at it does not move it).
fn run_prio(before: &str, caret: usize, op: Prio) -> Result<(String, usize), String> {
    let d = Document::parse(before.to_string(), &Defaults::default());
    let h = heading_index_at(&d.outline, caret).ok_or("Before first headline")?;
    let r = match op {
        Prio::Step(up) => priority_step(&d, h, up),
        Prio::Set(c) => set_priority(&d, h, Some(c)),
    }
    .map_err(|e| e.message().to_string())?;
    let mut delta = 0isize;
    let mut at = caret as isize;
    for s in &r.splices {
        if s.to <= caret && !(s.from == s.to && s.from == caret) {
            delta += s.insert.len() as isize - (s.to - s.from) as isize;
        } else if s.from < caret {
            at = s.from as isize + delta;
            delta = 0;
            break;
        }
    }
    Ok((apply_splices(before, &r.splices), (at + delta) as usize))
}
