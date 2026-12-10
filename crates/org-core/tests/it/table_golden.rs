//! Emacs 30.2 goldens for tables (`tools/org-golden-table.sh`).
//! Every op family is enabled in `ENABLED_OPS` with its arm in `run_table_golden` (`width:*` in 6b-1, the
//! row and column ops in 6b-2, `tab`, `s-tab` and `ret` in 6c-1, the column and move ops, `create:*` and
//! `convert-region:*` in 6c-2); a case of an op that is not listed would be skipped, and that fails.

/// Cases where our ops differ from Emacs 30.2, each with the reason. A listed case that matches fails too.
const KNOWN_DIFFS: &[&str] = &[
    // tools/org-golden-table.sh runs Emacs with LC_ALL=C, where org-table-align measures CJK, emoji and
    // combining marks with fake pixel widths (CJK 6 columns, an emoji 8, e + U+0301 2). Under
    // LC_ALL=C.UTF-8 Emacs 30.2 gives the string-width result we give (the `width:` goldens agree).
    "align-cjk",
    "align-combining",
    "align-emoji",
    "tab-wide", // `tab` realigns, so the same CJK pixel-width difference as `align-cjk`.
    // Emacs aligns "a<TAB>b" as 9 columns (the tab advancing to the next stop of its own string), but
    // its `string-width` is 10; we use `display_width` (10). Tabs inside cells are rare: a product call.
    "align-tabs",
    // Outside a table Emacs does nothing and moves point to the start of the buffer; `realign` is
    // `NotInTable` there and the editor reports it.
    "align-not-table",
    // With no newline at the end of the file Emacs glues the new rule onto the last row
    // ("| 1 | 22 ||---+----|"), which is no longer a table row, and leaves point at 2. We add the
    // line ending first, as Emacs does for a new row (`insert-row-eof-no-newline`). A product call.
    "hline-eof-no-newline",
    "hline-and-move-eof-no-newline",
    // Same LC_ALL=C pixel widths as `align-cjk`: Emacs pads "1" under a CJK cell to 12 columns.
    "insert-col-cjk",
    "convert-cjk",
    // org-table-create at a non-blank caret leaves point at the start of the buffer (it is not in the
    // table: the rule line is the first line and point went back to a position above it). We put the
    // caret on the new table's first line instead: jumping to the top of the file helps no one. The
    // text is the same as Emacs's, quirks included (rule first, rows not indented).
    "create-mid-line",
];

/// Ops that run against the goldens (`width`, `create` and `convert-region` stand for every `<op>:<arg>`).
/// Empty until 6b-1: a case of an op that is not listed is skipped and counted.
const ENABLED_OPS: &[&str] = &[
    "width",
    "align",
    "tab",
    "s-tab",
    "ret",
    "insert-row",
    "delete-row",
    "hline",
    "hline-and-move",
    "insert-col",
    "delete-col",
    "move-row-up",
    "move-row-down",
    "move-col-left",
    "move-col-right",
    "create",
    "convert-region",
];

/// What Emacs recorded for a case.
#[derive(Debug, PartialEq, Eq)]
enum Want {
    /// `.after.org` and the byte offset of `.after.point`.
    Edit(String, usize),
    /// `.error`: the message, or the prompt Emacs would have asked.
    Error(String),
    /// `.answer` of a `width:` case: `string-width` of its argument.
    Width(usize),
}

/// Every golden case: (name, before, cmd, expected).
fn cases() -> Vec<(String, String, String, Want)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/table");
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
        .unwrap_or_else(|| panic!("unexpected file {f} in golden/table"));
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
            let want = match (
                rd("after.org"),
                rd("after.point"),
                rd("error"),
                rd("answer"),
            ) {
                (Some(a), Some(p), None, None) => Want::Edit(
                    a,
                    p.trim_end()
                        .strip_prefix("point=")
                        .unwrap()
                        .parse()
                        .unwrap(),
                ),
                (None, None, Some(e), None) => Want::Error(e),
                (None, None, None, Some(a)) => Want::Width(
                    a.trim_end()
                        .strip_prefix("width=")
                        .unwrap()
                        .parse()
                        .unwrap(),
                ),
                _ => panic!("case {n} needs .after.org with .after.point, or .error, or .answer"),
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
    let op = &cmd.trim_end_matches('\n')[cmd.find("op=").expect("cmd has op=") + 3..];
    op.split(':').next().unwrap()
}

/// The `line=L col=C` of a cmd: 1-based line, 0-based character column.
fn line_col(cmd: &str) -> (usize, usize) {
    let num = |key: &str| -> usize {
        let rest = &cmd[cmd.find(key).unwrap() + key.len()..];
        rest[..rest.find(' ').unwrap()].parse().unwrap()
    };
    (num("line="), num("col="))
}

/// Byte offset of 1-based `line`, 0-based character `col`.
fn offset_of(text: &str, line: usize, col: usize) -> usize {
    let mut off = 0;
    for _ in 1..line {
        off += text[off..].find('\n').unwrap() + 1;
    }
    off + text[off..].chars().take(col).map(char::len_utf8).sum::<usize>()
}

fn enabled(op: &str) -> bool {
    ENABLED_OPS.contains(&op)
}

/// Runs one enabled case through our ops. Each enabling task adds its `match` arm here.
fn run_table_golden(name: &str, before: &str, cmd: &str) -> Result<Want, String> {
    match op_name(cmd) {
        "width" => {
            let arg = cmd.trim_end_matches('\n').split_once("op=width:").unwrap().1;
            Ok(Want::Width(org_core::display_width(arg)))
        }
        "align" => {
            let (line, col) = line_col(cmd);
            let doc = org_core::Document::parse(before.to_string(), &org_core::Defaults::default());
            let mut off = 0;
            for _ in 1..line {
                off += before[off..].find('\n').unwrap() + 1;
            }
            // `col` counts characters.
            off += before[off..].chars().take(col).map(char::len_utf8).sum::<usize>();
            match org_core::realign(&doc, off) {
                Ok(r) => Ok(Want::Edit(org_core::apply_splices(before, &r.splices), r.caret)),
                Err(e) => Err(format!("{e:?}")),
            }
        }
        o @ ("tab" | "s-tab" | "ret" | "insert-row" | "delete-row" | "hline" | "hline-and-move") => {
            let (line, col) = line_col(cmd);
            let doc = org_core::Document::parse(before.to_string(), &org_core::Defaults::default());
            let mut off = 0;
            for _ in 1..line {
                off += before[off..].find('\n').unwrap() + 1;
            }
            off += before[off..].chars().take(col).map(char::len_utf8).sum::<usize>();
            let below = cmd.trim_end_matches('\n').ends_with(":below");
            let r = match o {
                "tab" => org_core::next_cell(&doc, off, false),
                "s-tab" => org_core::next_cell(&doc, off, true),
                "ret" => org_core::next_row(&doc, off),
                "insert-row" => org_core::insert_row(&doc, off, below),
                "delete-row" => org_core::delete_row(&doc, off),
                "hline" => org_core::insert_hline(&doc, off, false),
                _ => org_core::insert_hline(&doc, off, true),
            };
            match r {
                Ok(r) => Ok(Want::Edit(org_core::apply_splices(before, &r.splices), r.caret)),
                Err(e) => Err(format!("{e:?}")),
            }
        }
        o @ ("insert-col" | "delete-col" | "move-row-up" | "move-row-down" | "move-col-left" | "move-col-right") => {
            let (line, col) = line_col(cmd);
            let doc = org_core::Document::parse(before.to_string(), &org_core::Defaults::default());
            let off = offset_of(before, line, col);
            let r = match o {
                "insert-col" => org_core::insert_column(&doc, off),
                "delete-col" => org_core::delete_column(&doc, off),
                "move-row-up" => org_core::move_row(&doc, off, true),
                "move-row-down" => org_core::move_row(&doc, off, false),
                "move-col-left" => org_core::move_column(&doc, off, true),
                _ => org_core::move_column(&doc, off, false),
            };
            match r {
                Ok(r) => Ok(Want::Edit(org_core::apply_splices(before, &r.splices), r.caret)),
                Err(e) => Err(format!("{e:?}")),
            }
        }
        "create" => {
            let (line, col) = line_col(cmd);
            let doc = org_core::Document::parse(before.to_string(), &org_core::Defaults::default());
            let off = offset_of(before, line, col);
            let arg = cmd.trim_end_matches('\n').split_once("op=create:").unwrap().1;
            let size = org_core::parse_table_size(arg).unwrap_or_else(|| panic!("case {name}: size {arg}"));
            match org_core::create_table(&doc, off, Some(size), None) {
                Ok(r) => Ok(Want::Edit(org_core::apply_splices(before, &r.splices), r.caret)),
                Err(e) => Err(format!("{e:?}")),
            }
        }
        "convert-region" => {
            // ARG is FROM-TO, 1-based line numbers: from the start of line FROM to the start of the line
            // after TO (the end of the text for the last line).
            let arg = cmd.trim_end_matches('\n').split_once("op=convert-region:").unwrap().1;
            let (from, to) = arg.split_once('-').unwrap();
            let line_start = |n: usize| {
                let mut o = 0;
                for _ in 1..n {
                    match before[o..].find('\n') {
                        Some(i) => o += i + 1,
                        None => return before.len(),
                    }
                }
                o
            };
            let from = line_start(from.parse().unwrap());
            let after = line_start(to.parse().unwrap());
            let to = before[after..].find('\n').map_or(before.len(), |i| after + i + 1);
            let doc = org_core::Document::parse(before.to_string(), &org_core::Defaults::default());
            match org_core::create_table(&doc, from, None, Some(from..to)) {
                Ok(r) => Ok(Want::Edit(org_core::apply_splices(before, &r.splices), r.caret)),
                Err(e) => Err(format!("{e:?}")),
            }
        }
        o => panic!("case {name}: op {o} is enabled but has no arm"),
    }
}

#[test]
fn table_goldens_match_emacs() {
    let all = cases();
    assert!(all.len() >= 50, "only {} cases", all.len());
    let (mut bad, mut stale, mut skipped) = (Vec::new(), Vec::new(), 0);
    for (name, before, cmd, want) in &all {
        if !enabled(op_name(cmd)) {
            skipped += 1;
            continue;
        }
        let got = run_table_golden(name, before, cmd);
        // An error matches an error: the message is Emacs's wording, not ours.
        let same = match (&got, want) {
            (Ok(g), w) => g == w,
            (Err(_), Want::Error(_)) => true,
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
    eprintln!("table goldens: {} ran, {skipped} skipped", all.len() - skipped);
    assert_eq!(skipped, 0, "every table op is enabled, no case may be skipped");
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

/// Every golden case's op has a run arm: nothing is skipped as "not enabled yet".
#[test]
fn no_table_case_skipped() {
    let all = cases();
    let skipped: Vec<&str> = all.iter().map(|c| op_name(&c.2)).filter(|o| !enabled(o)).collect();
    assert!(skipped.is_empty(), "ops without a run arm: {skipped:?}");
}
