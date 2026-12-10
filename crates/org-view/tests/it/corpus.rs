//! Read-only sweep over the user's real folders. `cargo test --release -p org-view -- --ignored`.
use org_core::{Defaults, Document, Startup};
use org_view::{classify, InitialFold, Styler, View};
use std::path::{Path, PathBuf};

fn org_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            org_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "org") {
            out.push(p);
        }
    }
}

#[test]
#[ignore]
fn styles_every_corpus_line() {
    let mut roots = Vec::new();
    if let Ok(users) = std::fs::read_dir("/mnt/c/Users") {
        roots.extend(users.flatten().map(|u| u.path().join("Documents/org")));
    }
    if let Some(h) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(h).join("org"));
    }
    let mut files = Vec::new();
    for r in roots.iter().filter(|r| r.is_dir()) {
        org_files(r, &mut files);
    }
    let mut checked = 0usize;
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let doc = Document::parse(text, &Defaults::default());
        let lines = classify(&doc);
        let view = View::new(&doc, &lines, InitialFold::Startup(Startup::ShowAll));
        let mut st = Styler::new();
        for row in view.rows() {
            let d = st.line(&doc, &lines, row, None);
            let at = |msg: &str| format!("{}:{}: {msg}", path.display(), row.line + 1);
            for &(ds, _rs, len) in &d.segs {
                for k in 0..len {
                    let x = ds + k;
                    assert_eq!(d.display_of(d.raw_of(x)), x, "{}", at(&format!("d={x}")));
                }
            }
            let end = d.text.len();
            assert_eq!(d.display_of(d.raw_of(end)), end, "{}", at("end"));
            checked += 1;
        }
    }
    eprintln!("{} files, {checked} rows", files.len());
}
