//! What an export starts from (plan 11, Task 8): the snapshot of a buffer, the folder it is offered,
//! the template it is set in, and what app data remembers of both per source file. No GPUI.
use crate::app_data::AppData;
use org_export::ir::{Export, Scope};
use org_export::{guess_kind, Template};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// App data: source file to the folder it was last exported to.
const DIRS_FILE: &str = "export-dirs.json";
/// App data: source file to the template last picked for it.
const TEMPLATES_FILE: &str = "export-templates.json";

/// A copy of what is exported, taken on the UI thread; the buffer is not looked at again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSnapshot {
    /// The file, or `untitled.org` in the fallback folder for a buffer with none (never written).
    pub source: PathBuf,
    pub text: String,
    pub scope: Scope,
    pub version: u64,
    pub stem: String,
}

/// `Err` is the echo text. `fallback_dir` (the index root, else home) places a buffer with no file.
pub fn snapshot_of(
    path: Option<&Path>,
    text: &str,
    lossy: bool,
    narrowed: Option<usize>,
    version: u64,
    fallback_dir: &Path,
) -> Result<ExportSnapshot, String> {
    if lossy {
        return Err("Not UTF-8: export is off for this file".to_string());
    }
    let source = path.map_or_else(|| fallback_dir.join("untitled.org"), Path::to_path_buf);
    let stem = source.file_stem().map_or_else(|| "untitled".to_string(), |s| s.to_string_lossy().into_owned());
    let scope = narrowed.map_or(Scope::File, Scope::Subtree);
    Ok(ExportSnapshot { source, text: text.to_string(), scope, version, stem })
}

/// The folder the save dialog opens in: the remembered one while it exists, else the source's.
pub fn start_dir(source: &Path, remembered: Option<&Path>) -> PathBuf {
    match remembered.filter(|d| d.is_dir()) {
        Some(d) => d.to_path_buf(),
        None => source.parent().map(Path::to_path_buf).unwrap_or_default(),
    }
}

/// The file's `#+EXPORT_TEMPLATE`, else the remembered one, else the first built-in of the guessed
/// kind, else `document`. `all` is the built-ins first, then the loaded user templates.
pub fn choose_template<'a>(e: &Export, remembered: Option<&str>, all: &'a [Template]) -> &'a Template {
    let named = |id: Option<&str>| id.and_then(|id| all.iter().find(|t| t.id == id));
    named(e.template.as_deref())
        .or_else(|| named(remembered))
        .or_else(|| {
            let kind = guess_kind(e);
            all.iter().find(|t| !t.user && t.kind == kind)
        })
        .or_else(|| named(Some("document")))
        .unwrap_or(&all[0])
}

pub fn remember_dir(data: &AppData, source: &Path, folder: &Path) -> std::io::Result<()> {
    remember(data, DIRS_FILE, source, &folder.to_string_lossy())
}

pub fn remembered_dir(data: &AppData, source: &Path) -> Option<PathBuf> {
    recall(data, DIRS_FILE, source).map(PathBuf::from)
}

pub fn remember_template(data: &AppData, source: &Path, id: &str) -> std::io::Result<()> {
    remember(data, TEMPLATES_FILE, source, id)
}

pub fn remembered_template(data: &AppData, source: &Path) -> Option<String> {
    recall(data, TEMPLATES_FILE, source)
}

/// A missing or unreadable file is an empty map.
fn load(data: &AppData, name: &str) -> BTreeMap<String, String> {
    data.read(name).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn remember(data: &AppData, name: &str, source: &Path, value: &str) -> std::io::Result<()> {
    let mut map = load(data, name);
    map.insert(source.to_string_lossy().into_owned(), value.to_string());
    data.write(name, &serde_json::to_string_pretty(&map)?)
}

fn recall(data: &AppData, name: &str, source: &Path) -> Option<String> {
    load(data, name).remove(source.to_string_lossy().as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use org_core::{Defaults, Document};
    use org_export::builtins;

    #[test]
    fn snapshot_scope_and_refusals() {
        let (path, home) = (Path::new("/notes/book.org"), Path::new("/home/someone"));
        let mut text = "* One\n** Two\n".to_string();
        let s = snapshot_of(Some(path), &text, false, Some(3), 7, home).unwrap();
        text.push_str("* later\n");
        assert_eq!(
            s,
            ExportSnapshot {
                source: path.to_path_buf(),
                text: "* One\n** Two\n".to_string(),
                scope: Scope::Subtree(3),
                version: 7,
                stem: "book".to_string(),
            }
        );
        assert_eq!(snapshot_of(Some(path), &text, false, None, 7, home).unwrap().scope, Scope::File);
        assert_eq!(snapshot_of(Some(path), &text, true, None, 7, home), Err("Not UTF-8: export is off for this file".to_string()));
        let untitled = snapshot_of(None, &text, false, None, 0, home).unwrap();
        assert_eq!((untitled.source, untitled.stem.as_str()), (home.join("untitled.org"), "untitled"));
    }

    #[test]
    fn choose_template_order() {
        let export = |text: &str| org_export::ir::org_to_ir(&Document::parse(text.to_string(), &Defaults::default()), Scope::File, "x");
        let mut all = builtins();
        // A user template of the guessed kind: never a default.
        let mut mine = all.iter().find(|t| t.id == "resume-classic").unwrap().clone();
        (mine.id, mine.user) = ("mine".to_string(), true);
        all.push(mine);
        let resume = "* Ada\n** Engineer\n:PROPERTIES:\n:DATES: 2020\n:END:\n** Author\n:PROPERTIES:\n:ORG: Press\n:END:\n";
        let pick = |text: &str, remembered: Option<&str>| choose_template(&export(text), remembered, &all).id.clone();

        assert_eq!(pick(&format!("#+EXPORT_TEMPLATE: novel\n{resume}"), Some("article")), "novel", "keyword first");
        assert_eq!(pick(&format!("#+EXPORT_TEMPLATE: nope\n{resume}"), Some("article")), "article", "unknown keyword");
        assert_eq!(pick(resume, Some("gone")), "resume-classic", "unknown remembered: the guess");
        assert_eq!(pick(resume, None), "resume-classic");
        assert_eq!(pick("just text\n", None), "document");
        assert_eq!(pick("#+TO: Ada\nDear Ada\n", None), "letter");
        assert_eq!(pick("#+EXPORT_TEMPLATE: mine\n", None), "mine", "a user template when named");
        assert_eq!(pick("", Some("mine")), "mine", "or picked");
    }

    #[test]
    fn start_dir_prefers_remembered_existing_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let notes = tmp.path().join("notes");
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap(); // gate: allowed
        let (a, b) = (notes.join("a.org"), notes.join("b.org"));
        let data = AppData::new(tmp.path().join("data"), &[]).unwrap();

        remember_dir(&data, &a, &out).unwrap(); // gate: allowed
        remember_dir(&data, &b, &notes).unwrap(); // gate: allowed
        remember_template(&data, &a, "novel").unwrap(); // gate: allowed
        remember_template(&data, &b, "article").unwrap(); // gate: allowed
        assert_eq!(remembered_dir(&data, &a), Some(out.clone()));
        assert_eq!(remembered_dir(&data, &b), Some(notes.clone()));
        assert_eq!(remembered_template(&data, &a).as_deref(), Some("novel"));
        assert_eq!(remembered_template(&data, &b).as_deref(), Some("article"));
        assert_eq!(remembered_template(&data, &notes.join("c.org")), None);
        let stored = |name: &str| serde_json::from_str::<serde_json::Value>(&data.read(name).unwrap()).unwrap();
        assert_eq!(stored("export-dirs.json")[a.to_str().unwrap()], out.to_str().unwrap());
        assert_eq!(stored("export-templates.json")[a.to_str().unwrap()], "novel");

        assert_eq!(start_dir(&a, remembered_dir(&data, &a).as_deref()), out);
        std::fs::remove_dir(&out).unwrap(); // gate: allowed
        assert_eq!(start_dir(&a, remembered_dir(&data, &a).as_deref()), notes);
        assert_eq!(start_dir(&a, None), notes);
    }
}
