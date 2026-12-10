use org_core::{
    Document, apply_splices, demote_subtree, move_down, move_up, promote_subtree, OpResult,
};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

/// Failure lines (`path:offset: message`) for one document; empty means clean.
pub fn check_text(path: &str, text: &str) -> Vec<String> {
    match catch_unwind(AssertUnwindSafe(|| check_inner(path, text))) {
        Ok(v) => v,
        Err(_) => vec![format!("{path}:0: panic while parsing or editing")],
    }
}

/// Number of headlines in `text` (for the summary line).
pub fn headline_count(text: &str) -> usize {
    catch_unwind(|| Document::parse(text.to_string(), &Default::default()).outline.headlines.len())
        .unwrap_or(0)
}

fn ok_at(text: &str, i: usize) -> bool {
    i <= text.len() && text.is_char_boundary(i)
}

fn trim_eol(s: &str) -> &str {
    s.trim_end_matches(['\n', '\r'])
}

fn apply(doc: &Document, r: &OpResult) -> String {
    apply_splices(&doc.text, &r.splices)
}

fn check_inner(path: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let doc = Document::parse(text.to_string(), &Default::default());
    let hs = &doc.outline.headlines;
    let n = hs.len();
    let mut fail = |off: usize, msg: String| out.push(format!("{path}:{off}: {msg}"));

    let mut prev_start: Option<usize> = None;
    let mut bad_ranges = false;
    for (i, h) in hs.iter().enumerate() {
        let mut ranges = vec![
            ("line_start", h.line_start),
            ("line_end", h.line_end),
            ("next_line", h.next_line),
            ("subtree_end", h.subtree_end),
        ];
        for r in [&h.keyword, &h.priority, &h.tags, &h.planning].into_iter().flatten().chain(std::iter::once(&h.title)) {
            ranges.push(("range.start", r.start));
            ranges.push(("range.end", r.end));
        }
        for (name, v) in ranges {
            if !ok_at(text, v) {
                fail(h.line_start, format!("headline {i}: {name} {v} out of bounds or not a char boundary"));
                bad_ranges = true;
            }
        }
        if bad_ranges {
            continue;
        }
        if !(h.line_start < h.next_line && h.next_line <= h.subtree_end) {
            fail(h.line_start, format!("headline {i}: line_start < next_line <= subtree_end violated"));
        }
        if let Some(p) = prev_start {
            if h.line_start <= p {
                fail(h.line_start, format!("headline {i}: not sorted"));
            }
        }
        prev_start = Some(h.line_start);
        if h.subtree_end_idx <= i || h.subtree_end_idx > n {
            fail(h.line_start, format!("headline {i}: bad subtree_end_idx"));
        } else if h.subtree_end_idx < n && hs[h.subtree_end_idx].line_start != h.subtree_end {
            fail(h.line_start, format!("headline {i}: subtree_end differs from next outside headline"));
        }
        if let Some(p) = h.parent {
            if p >= i || hs[p].subtree_end < h.subtree_end || hs[p].level >= h.level {
                fail(h.line_start, format!("headline {i}: subtree does not nest in parent {p}"));
            }
        }
    }
    if bad_ranges {
        return out;
    }

    // Naive independent headline detection.
    let bom = text.starts_with('\u{FEFF}');
    let mut naive = Vec::new();
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let body = if pos == 0 && bom { &line[3..] } else { line };
        let stars = body.bytes().take_while(|&b| b == b'*').count();
        if stars > 0 && body.as_bytes().get(stars) == Some(&b' ') {
            naive.push(pos + if pos == 0 && bom { 3 } else { 0 });
        }
        pos += line.len();
    }
    let found: Vec<usize> = hs.iter().map(|h| h.line_start).collect();
    if naive != found {
        let off = naive.iter().zip(&found).find(|(a, b)| a != b).map(|(a, _)| *a)
            .unwrap_or_else(|| *naive.get(found.len()).or(found.get(naive.len())).unwrap_or(&0));
        fail(off, format!("headline set differs from naive line test (naive {}, parsed {})", naive.len(), found.len()));
    }

    // Round trips on up to 200 evenly spaced headlines.
    let step = n.div_ceil(200).max(1);
    for i in (0..n).step_by(step) {
        let at = hs[i].line_start;
        if let Ok(d) = demote_subtree(&doc, at) {
            let t1 = apply(&doc, &d);
            let d1 = Document::parse(t1, &Default::default());
            match promote_subtree(&d1, at) {
                Ok(p) if apply(&d1, &p) == text => {}
                _ => fail(at, "demote_subtree then promote_subtree does not restore the text".into()),
            }
        } else {
            fail(at, "demote_subtree failed".into());
        }
        if hs[i].prev_sibling.is_some() {
            match move_up(&doc, at) {
                Ok(r) => {
                    let d1 = Document::parse(apply(&doc, &r), &Default::default());
                    match move_down(&d1, r.caret) {
                        Ok(b) if trim_eol(&apply(&d1, &b)) == trim_eol(text) => {}
                        _ => fail(at, "move_up then move_down does not restore the text".into()),
                    }
                }
                Err(e) => fail(at, format!("move_up failed: {}", e.message())),
            }
        }
    }
    out
}

use org_index::is_indexed_path;

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let Ok(rel) = p.strip_prefix(root) else { continue };
        if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(root, &p, out);
        } else if ft.is_file() && is_indexed_path(rel) {
            out.push(p);
        }
    }
}

/// Check every indexed file under `dirs` (read only). Prints failures; returns the failure count.
pub fn run(dirs: &[PathBuf]) -> usize {
    let (mut files, mut heads, mut fails, mut skipped) = (0, 0, 0, 0);
    for d in dirs {
        let mut paths = Vec::new();
        walk(d, d, &mut paths);
        for p in paths {
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(text) = String::from_utf8(bytes) else {
                skipped += 1;
                continue;
            };
            files += 1;
            heads += headline_count(&text);
            for line in check_text(&p.display().to_string(), &text) {
                fails += 1;
                println!("{line}");
            }
        }
    }
    println!("checked {files} files, {heads} headlines, {fails} failures, {skipped} skipped (non-UTF-8)");
    fails
}
