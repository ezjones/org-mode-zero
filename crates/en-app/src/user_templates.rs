//! User templates from `<app data>/templates/<id>/` (plan 11, Task 10f; see docs/user/templates.md).
//! Read-only, and called off the UI thread. A file is read only if its canonical path is inside the
//! canonical folder of its template, so no link leads out.
use org_export::{builtin, builtins, user_template, Template};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The most one template's folder may hold.
pub const USER_TEMPLATE_MAX_BYTES: u64 = 50 << 20;

/// What a reader or an export chooses from.
#[derive(Debug, Clone, PartialEq)]
pub struct Templates {
    /// The built-ins first, then the user templates that loaded.
    pub all: Vec<Template>,
    /// Id and error of each user template that did not.
    pub failed: Vec<(String, String)>,
}

impl Templates {
    pub fn builtin() -> Templates {
        Templates { all: builtins(), failed: Vec::new() }
    }

    /// The built-ins, and what `<data_dir>/templates/` holds.
    pub fn load(data_dir: Option<&Path>) -> Templates {
        let mut out = Templates::builtin();
        for loaded in data_dir.map(load_all).unwrap_or_default() {
            match loaded {
                Ok(t) => out.all.push(t),
                Err(e) => out.failed.push(e),
            }
        }
        out
    }

    pub fn get(&self, id: &str) -> Option<&Template> {
        self.all.iter().find(|t| t.id == id)
    }
}

/// Every `<data_dir>/templates/<id>/`, in name order: the template, or its id and why it cannot be
/// used. A missing `templates/` folder is an empty list.
pub fn load_all(data_dir: &Path) -> Vec<Result<Template, (String, String)>> {
    let Ok(root) = data_dir.join("templates").canonicalize() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&root) else { return Vec::new() };
    let mut names: Vec<_> = entries.filter_map(|e| Some(e.ok()?.file_name())).collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| {
            let path = root.join(&name);
            let name = name.to_string_lossy().into_owned();
            let real_folder = std::fs::symlink_metadata(&path).ok()?.is_dir();
            let linked = std::fs::read_link(&path).is_ok();
            // Hidden entries and plain files are not templates.
            if name.starts_with('.') || !(real_folder || linked) {
                return None;
            }
            // Never in a built-in's place.
            let id = if builtin(&name).is_some() { format!("user:{name}") } else { name };
            let loaded = if linked {
                Err("linked template folders are not read".to_string())
            } else {
                load(&root, &path, &id)
            };
            Some(loaded.map_err(|e| (id, e)))
        })
        .collect()
}

/// A file to read: its `/` path in the template's folder, its canonical path and its size.
struct Found {
    name: String,
    path: PathBuf,
    len: u64,
}

/// The template in `folder`, an entry of the canonical `root`.
fn load(root: &Path, folder: &Path, id: &str) -> Result<Template, String> {
    let folder = folder.canonicalize().map_err(|e| e.to_string())?;
    if !folder.starts_with(root) {
        return Err("linked template folders are not read".to_string());
    }
    let (found, outside) = find(&folder)?;
    let mut room = USER_TEMPLATE_MAX_BYTES;
    let too_big = || format!("larger than {} MiB", USER_TEMPLATE_MAX_BYTES >> 20);
    // All the sizes before the first read.
    found.iter().try_fold(0u64, |sum, f| sum.checked_add(f.len).filter(|n| *n <= room)).ok_or_else(too_big)?;
    let (mut toml, mut main, mut sample, mut files) = (None, None, None, Vec::new());
    for f in found {
        let mut bytes = Vec::new();
        // One past the room left, so that a file grown since is seen.
        std::fs::File::open(&f.path)
            .and_then(|file| file.take(room + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", f.name))?;
        room = room.checked_sub(bytes.len() as u64).ok_or_else(too_big)?;
        let text = |bytes| String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", f.name));
        match f.name.as_str() {
            "template.toml" => toml = Some(text(bytes)?),
            "template.typ" => main = Some(text(bytes)?),
            "sample.org" => sample = Some(text(bytes)?),
            _ => files.push((f.name, bytes)),
        }
    }
    // One that is there but links out says so.
    for (name, there) in [("template.toml", toml.is_some()), ("template.typ", main.is_some())] {
        if !there && outside.iter().any(|n| n == name) {
            return Err(format!("{name} links outside the template folder; it is not read"));
        }
    }
    let toml = toml.ok_or("template.toml is missing")?;
    user_template(id, &toml, main.unwrap_or_default(), files, sample)
}

/// The regular files under the canonical `folder`, by name, and the names of the links that leave it.
/// Linked folders are not entered.
fn find(folder: &Path) -> Result<(Vec<Found>, Vec<String>), String> {
    let (mut found, mut outside) = (Vec::new(), Vec::new());
    let mut dirs = vec![(folder.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            let name = format!("{prefix}{name}");
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else { continue };
            // A dangling link is no file.
            let Ok(path) = entry.path().canonicalize() else { continue };
            if !path.starts_with(folder) {
                outside.push(name);
                continue;
            }
            if meta.is_dir() {
                dirs.push((path, format!("{name}/")));
                continue;
            }
            let Ok(target) = std::fs::metadata(&path) else { continue };
            if target.is_file() {
                found.push(Found { name, path, len: target.len() });
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((found, outside))
}
