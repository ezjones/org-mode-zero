//! Icons and colours of folders, kept in app data (never in the user's folders).
use crate::sidebar_rows::rel_str;
use std::collections::BTreeMap;
use std::path::Path;

pub const FOLDER_STYLES_FILE: &str = "folder-styles.json";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stored {
    pub icon: Option<String>,
    pub color: Option<String>,
}

/// root (lossy string) -> rel path -> style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderStyles {
    map: BTreeMap<String, BTreeMap<String, Stored>>,
}

fn root_key(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

impl FolderStyles {
    pub fn from_json(s: &str) -> FolderStyles {
        FolderStyles { map: serde_json::from_str(s).unwrap_or_default() }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self.map).unwrap_or_else(|_| "{}".into())
    }

    pub fn get(&self, root: &Path, rel: &Path) -> Option<&Stored> {
        self.map.get(&root_key(root))?.get(&rel_str(rel))
    }

    pub fn set(&mut self, root: &Path, rel: &Path, s: Option<Stored>) {
        let (rk, k) = (root_key(root), rel_str(rel));
        match s.filter(|s| s.icon.is_some() || s.color.is_some()) {
            Some(s) => {
                self.map.entry(rk).or_default().insert(k, s);
            }
            None => {
                if let Some(m) = self.map.get_mut(&rk) {
                    m.remove(&k);
                    if m.is_empty() {
                        self.map.remove(&rk);
                    }
                }
            }
        }
    }

    /// Moves the entry and every entry under it from `old_rel` to `new_rel`.
    pub fn retarget(&mut self, root: &Path, old_rel: &Path, new_rel: &Path) {
        let (old, new) = (rel_str(old_rel), rel_str(new_rel));
        let Some(m) = self.map.get_mut(&root_key(root)) else { return };
        let under = format!("{old}/");
        let hits: Vec<String> =
            m.keys().filter(|k| **k == old || k.starts_with(&under)).cloned().collect();
        let moved: Vec<(String, Stored)> = hits
            .into_iter()
            .filter_map(|k| {
                let v = m.remove(&k)?;
                Some((format!("{new}{}", &k[old.len()..]), v))
            })
            .collect();
        m.extend(moved);
    }
}
