use en_app::app_data::{default_dir, AppData};

#[test]
fn old_folder_only_is_moved_and_settings_stay_readable() {
    let base = tempfile::tempdir().unwrap();
    let old = base.path().join("emacsnext");
    std::fs::create_dir_all(&old).unwrap(); // gate: allowed
    AppData::new(old.clone(), &[]).unwrap().write("settings.json", "{\"root\":\"x\"}").unwrap();
    let (dir, note) = default_dir(base.path());
    assert_eq!(dir, base.path().join("orgzero"));
    assert!(note.is_none(), "{note:?}");
    assert!(!old.exists());
    assert_eq!(AppData::new(dir, &[]).unwrap().read("settings.json").as_deref(), Some("{\"root\":\"x\"}"));
}

#[test]
fn both_exist_new_is_used_old_untouched() {
    let base = tempfile::tempdir().unwrap();
    let (old, new) = (base.path().join("emacsnext"), base.path().join("orgzero"));
    std::fs::create_dir_all(&old).unwrap(); // gate: allowed
    std::fs::create_dir_all(&new).unwrap(); // gate: allowed
    AppData::new(old.clone(), &[]).unwrap().write("settings.json", "old").unwrap();
    let (dir, note) = default_dir(base.path());
    assert_eq!(dir, new);
    assert!(note.is_none());
    assert_eq!(AppData::new(old, &[]).unwrap().read("settings.json").as_deref(), Some("old"));
    assert_eq!(AppData::new(new, &[]).unwrap().read("settings.json"), None);
}

#[test]
fn neither_exists_new_path_created_on_first_write() {
    let base = tempfile::tempdir().unwrap();
    let (dir, note) = default_dir(base.path());
    assert_eq!(dir, base.path().join("orgzero"));
    assert!(note.is_none());
    assert!(!dir.exists());
    AppData::new(dir.clone(), &[]).unwrap().write("settings.json", "{}").unwrap();
    assert!(dir.join("settings.json").is_file());
    assert!(!base.path().join("emacsnext").exists());
}

#[test]
fn orgsidian_folder_is_moved_to_orgzero_with_its_files() {
    let base = tempfile::tempdir().unwrap();
    let old = base.path().join("orgsidian");
    std::fs::create_dir_all(&old).unwrap(); // gate: allowed
    AppData::new(old.clone(), &[]).unwrap().write("settings.json", "{\"root\":\"y\"}").unwrap();
    let (dir, note) = default_dir(base.path());
    assert_eq!(dir, base.path().join("orgzero"));
    assert!(note.is_none(), "{note:?}");
    assert!(!old.exists());
    assert_eq!(AppData::new(dir, &[]).unwrap().read("settings.json").as_deref(), Some("{\"root\":\"y\"}"));
}
