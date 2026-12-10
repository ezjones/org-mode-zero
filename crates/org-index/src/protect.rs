//! One guard shared by `index --cache-dir` and `gen-fixtures`: refuse paths inside the user's org
//! folders (WSL, Windows and UNC spellings) or the indexed root.
use std::path::{Path, PathBuf};

pub fn normalize(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() { p.to_path_buf() } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::ParentDir => { out.pop(); }
            std::path::Component::CurDir => {}
            c => out.push(c),
        }
    }
    // Resolve symlinks through the deepest existing ancestor.
    let mut tail = PathBuf::new();
    let mut cur = out.clone();
    loop {
        if let Ok(c) = cur.canonicalize() {
            return c.join(tail);
        }
        match (cur.file_name().map(|s| s.to_owned()), cur.parent().map(|p| p.to_path_buf())) {
            (Some(n), Some(par)) => { tail = Path::new(&n).join(tail); cur = par; }
            _ => return out,
        }
    }
}

/// The protected org folders: `<home>/org` and every existing `<mnt>/<drive>/Users/<name>/Documents/org`.
/// Read from the file system at call time; nothing is named literally.
pub fn protected_roots_from(home: Option<&Path>, mnt: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = home.map(|h| h.join("org")).into_iter().collect();
    let subdirs = |p: &Path| -> Vec<PathBuf> {
        let mut d: Vec<PathBuf> =
            std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        d.sort();
        d
    };
    for drive in subdirs(mnt) {
        for user in subdirs(&drive.join("Users")) {
            let org = user.join("Documents").join("org");
            if org.is_dir() {
                v.push(org);
            }
        }
    }
    v
}

/// Map any spelling to a canonical `/`-separated string: drive paths become `/mnt/<drive>/...`,
/// `\\wsl.localhost\<distro>\...` and `\\wsl$\<distro>\...` become the plain Linux path. Paths under
/// `/mnt/<drive>/` (and every path on Windows) are folded to lowercase, as those file systems are
/// case-insensitive.
fn key(p: &str) -> String {
    let mut s = p.replace('\\', "/");
    // Windows verbatim prefixes: `\\?\UNC\server\share` is `//server/share`, `\\?\C:\x` is `C:/x`.
    if s.get(..8).is_some_and(|h| h.eq_ignore_ascii_case("//?/unc/")) {
        s = format!("//{}", &s[8..]);
    } else if s.starts_with("//?/") {
        s = s[4..].to_string();
    }
    let lower = s.to_ascii_lowercase();
    for pre in ["//wsl.localhost/", "//wsl$/"] {
        if lower.starts_with(pre) {
            let rest = &s[pre.len()..];
            s = match rest.find('/') {
                Some(i) => rest[i..].to_string(),
                None => "/".to_string(),
            };
            break;
        }
    }
    let b = s.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'/') {
        s = format!("/mnt/{}{}", (b[0] as char).to_ascii_lowercase(), &s[2..]);
    }
    // Resolve `.`, `..` and empty components lexically.
    let mut parts: Vec<&str> = Vec::new();
    for c in s.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    let mut out = format!("/{}", parts.join("/"));
    let drive = parts.len() >= 2 && parts[0].eq_ignore_ascii_case("mnt") && parts[1].len() == 1;
    if drive || cfg!(windows) {
        out.make_ascii_lowercase();
    }
    out
}

fn is_absolute_spelling(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/')
        || p.starts_with('\\')
        || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

fn inside(path: &str, prot: &str) -> bool {
    path == prot || path.strip_prefix(prot).is_some_and(|r| prot == "/" || r.starts_with('/'))
}

/// True when the key is `/home/<one component>/org` or below: the WSL home org folder of any
/// user, however it is reached (UNC from Windows, or a different `$HOME`).
fn in_any_home_org(key: &str) -> bool {
    let mut it = key.split('/').filter(|c| !c.is_empty());
    it.next().is_some_and(|c| c == "home") && it.next().is_some() && it.next().is_some_and(|c| c == "org")
}

/// `Err(protected)` names the protected folder that `path` is inside (or equal to).
pub fn check_not_protected(path: &Path, extra: &[&Path]) -> Result<(), String> {
    let keys_of = |p: &Path| {
        // Key the raw spelling only when it is absolute, a drive path or UNC; relative ones go
        // through `normalize`, which makes them absolute.
        let raw = p.to_string_lossy();
        let mut v = Vec::new();
        if is_absolute_spelling(&raw) {
            v.push(key(&raw));
        }
        v.push(key(&normalize(p).to_string_lossy()));
        v
    };
    let paths = keys_of(path);
    let mut prot = protected_roots_from(dirs::home_dir().as_deref(), Path::new("/mnt"));
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        prot.push(h.join("org"));
    }
    if let Some(d) = dirs::document_dir() {
        prot.push(d.join("org"));
    }
    if let Some(k) = paths.iter().find(|k| in_any_home_org(k)) {
        return Err(k.clone());
    }
    prot.extend(extra.iter().map(|p| p.to_path_buf()));
    for p in prot {
        let keys = keys_of(&p);
        if paths.iter().any(|n| keys.iter().any(|k| inside(n, k))) {
            return Err(p.display().to_string());
        }
    }
    Ok(())
}
