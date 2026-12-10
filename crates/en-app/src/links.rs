//! Following links (plan 5, Task 10a-1: internal and `file:` Org links). Nothing here runs a program.
use crate::workspace::{JumpTo, Workspace};
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{parse_link, LinkTarget};
use std::path::{Component, Path, PathBuf};

/// What `~/` means in a link under `root` (its string form): the WSL home for a `\\wsl.localhost` or `\\wsl$`
/// root (`\\wsl.localhost\<distro>\home\<user>`), nothing for any other root (the OS home applies).
pub fn link_home(root: &str) -> Option<String> {
    let prefix = ["\\\\wsl.localhost\\", "\\\\wsl$\\"].into_iter().find(|p| root.starts_with(p))?;
    let parts: Vec<&str> = root[prefix.len()..].split('\\').collect();
    if parts.len() >= 3 && !parts[0].is_empty() && parts[1] == "home" && !parts[2].is_empty() {
        Some(format!("{prefix}{}", parts[..3].join("\\")))
    } else {
        None
    }
}

/// `%XX` escapes decoded once; `None` when `s` has none or the result is not UTF-8.
pub(crate) fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let (mut i, mut any) = (0, false);
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() && b.get(i + 1).copied().and_then(hex).is_some() && b.get(i + 2).copied().and_then(hex).is_some() {
            out.push((hex(b[i + 1]).unwrap() * 16 + hex(b[i + 2]).unwrap()) as u8);
            i += 3;
            any = true;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    any.then(|| String::from_utf8(out).ok()).flatten()
}

/// `.` and `..` folded away without touching the disk (so a tab's path compares equal).
pub(crate) fn tidy(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// A link's file path: `~/` is `home`, an absolute path stays, anything else is relative to `base`.
pub(crate) fn resolve(path: &str, base: &Path, home: &Path) -> PathBuf {
    let p = match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    };
    tidy(&if p.is_absolute() { p } else { base.join(p) })
}

/// Offset of the start of 1-based line `n`; the last line when the text is shorter.
pub fn line_start(text: &str, n: usize) -> usize {
    let mut at = 0;
    for _ in 1..n.max(1) {
        match text[at..].find('\n') {
            Some(i) if at + i + 1 < text.len() => at += i + 1,
            _ => break,
        }
    }
    at
}

/// A UNC path (`\\\\host\\share`, `//host/share`) other than WSL's: statting it would reach out to that host.
pub(crate) fn is_foreign_unc(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('/', "\\");
    s.starts_with("\\\\")
        && !["\\\\wsl.localhost\\", "\\\\wsl$\\"].iter().any(|w| s.to_ascii_lowercase().starts_with(w))
}

/// `org-open-at-point` for the link whose target text is `target`, from editor `ed`.
pub(crate) fn follow(ws: &mut Workspace, ed: &Entity<OrgEditor>, target: String, cx: &mut Context<Workspace>) {
    let ed = ed.clone();
    ws.later(cx, move |w, window, cx| {
        let Some(from) = ed.read(cx).path(cx).cloned() else { return };
        match parse_link(&target) {
            LinkTarget::Internal(s) => {
                w.record_place(ed.read(cx).point(), cx);
                w.jump_search(&ed, &s, cx);
                w.record_place(ed.read(cx).point(), cx);
            }
            LinkTarget::File { path, search } => follow_file(w, &ed, &from, path, search, window, cx),
            LinkTarget::Id { id, search } => follow_id(w, &ed, &id, search, window, cx),
            LinkTarget::Web(u) => open_web(w, &u, cx),
            LinkTarget::Other { kind, rest } if kind.eq_ignore_ascii_case("pdf") => {
                let (path, search) = match rest.split_once("::") {
                    Some((p, o)) if !o.is_empty() => (p.to_string(), Some(o.to_string())),
                    Some((p, _)) => (p.to_string(), None),
                    None => (rest, None),
                };
                follow_file(w, &ed, &from, path, search, window, cx)
            }
            LinkTarget::Other { kind, .. } => w.message(format!("Links of type {kind}: are not followed yet"), cx),
        }
    });
}

/// Extensions that open in the system's application; anything else is only revealed.
const OPEN_EXTENSIONS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic", "txt", "md", "csv", "json", "html", "htm",
    "epub", "mobi", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "mp3", "m4a", "wav", "ogg", "flac",
    "mp4", "mov", "mkv", "webm", "avi",
];

fn opens_externally(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| OPEN_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// `http(s)` links: one opener call with the URL as one argv element; no shell is involved.
fn open_web(w: &mut Workspace, url: &str, cx: &mut Context<Workspace>) {
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return w.message("Not opening the link: the URL has spaces, control characters or a quote", cx);
    }
    let argv = crate::reveal::open_argv(crate::reveal::current_os(), url);
    if let Err(e) = crate::reveal::run(&argv) {
        w.message(format!("Could not open the link: {e}"), cx);
    }
}

fn follow_file(w: &mut Workspace, ed: &Entity<OrgEditor>, from: &Path, path: String, search: Option<String>, window: &mut Window, cx: &mut Context<Workspace>) {
    let home = link_home(&w.root().to_string_lossy()).map(PathBuf::from).unwrap_or_else(|| w.home().to_path_buf());
    let base = from.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut full = resolve(&path, &base, &home);
    if is_foreign_unc(&full) {
        return w.message(format!("Not opening {}: network paths are not followed", path), cx);
    }
    if !full.exists() {
        if let Some(d) = percent_decode(&path) {
            let alt = resolve(&d, &base, &home);
            if !is_foreign_unc(&alt) && alt.exists() {
                full = alt;
            }
        }
    }
    if !full.exists() {
        return w.message(format!("{} does not exist", full.display()), cx);
    }
    let is_org = full.extension().is_some_and(|e| e.eq_ignore_ascii_case("org")) && full.is_file();
    if !is_org {
        // A symlink is judged by what it points at: only a regular file with an allowed extension opens.
        let real = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
        if real.is_file() && opens_externally(&full) && opens_externally(&real) {
            let argv = crate::reveal::open_argv(crate::reveal::current_os(), &full.to_string_lossy());
            if let Err(e) = crate::reveal::run(&argv) {
                w.message(format!("Could not open {}: {e}", full.display()), cx);
            }
        } else {
            w.reveal_path(&full, cx);
            if w.echo().is_none() {
                w.message(format!("{} shown in the file manager", full.display()), cx);
            }
        }
        return;
    }
    w.record_place(ed.read(cx).point(), cx);
    match search {
        None => w.open_at(&full, JumpTo::Open, window, cx),
        Some(s) => match s.parse::<usize>() {
            Ok(n) if s.bytes().all(|b| b.is_ascii_digit()) => w.open_at(&full, JumpTo::Line(n), window, cx),
            _ => w.open_at(&full, JumpTo::Search(s), window, cx),
        },
    }
}

/// The entry of `doc` with this ID: `Some(None)` is the file-level drawer, which wins over headings.
pub(crate) fn id_in(doc: &org_core::Document, id: &str) -> Option<Option<usize>> {
    if doc.id(None) == Some(id) {
        return Some(None);
    }
    (0..doc.outline.headlines.len()).find(|&i| doc.id(Some(i)) == Some(id)).map(Some)
}

/// `id:` links: the open editors' live documents first (file-level drawer included), then the index.
fn follow_id(w: &mut Workspace, from: &Entity<OrgEditor>, id: &str, search: Option<String>, window: &mut Window, cx: &mut Context<Workspace>) {
    let narrow = w.settings().follow_link_narrows;
    let nope = |w: &mut Workspace, cx: &mut Context<Workspace>| w.message(format!("Cannot find entry with ID \"{id}\""), cx);
    let live = w.live_panels(cx).into_iter().find_map(|p| {
        let (path, ed) = (p.read(cx).path()?.to_path_buf(), p.read(cx).editor()?.clone());
        Some((path, id_in(ed.read(cx).document(cx), id)?))
    });
    let dup = w.index().is_some_and(|ix| ix.duplicate_ids.contains_key(id));
    let (path, heading) = match live {
        Some(l) => l,
        None => {
            let Some(loc) = w.index().and_then(|ix| ix.resolve_id(id).cloned()) else { return nope(w, cx) };
            let full = w.root().join(&loc.rel_path);
            w.record_place(from.read(cx).point(), cx);
            match (loc.offset, search) {
                (Some(o), None) => w.open_heading(&full, o, narrow, window, cx),
                (Some(o), Some(s)) => match w.find_tab_editor(&full, cx) {
                    Some(_) => {
                        w.open_heading(&full, o, narrow, window, cx);
                        // The view the heading opened in, which may be a new one.
                        if let Some(ed) = w.find_tab_editor(&full, cx) {
                            w.jump_search(&ed, &s, cx);
                        }
                    }
                    None => w.open_at(&full, JumpTo::Search(s), window, cx),
                },
                (None, None) => w.open_file(&full, window, cx),
                (None, Some(s)) => w.open_at(&full, JumpTo::Search(s), window, cx),
            }
            if dup {
                w.message(format!("Duplicate ID \"{id}\": several entries have it; went to the first"), cx);
            }
            return;
        }
    };
    w.record_place(from.read(cx).point(), cx);
    w.open_file(&path, window, cx);
    let Some(ed) = w.find_tab_editor(&path, cx) else { return };
    if let Some(i) = heading {
        ed.update(cx, |e, cx| if narrow { e.narrow_to_heading(i, cx) } else { e.jump_to_heading(i, cx) });
    }
    if let Some(s) = search {
        w.jump_search(&ed, &s, cx);
    }
    ed.read(cx).focus_handle().clone().focus(window, cx);
    if dup {
        w.message(format!("Duplicate ID \"{id}\": several entries have it; went to the first"), cx);
    }
}
