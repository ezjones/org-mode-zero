//! Linux matches a window to its desktop entry (name and icon in the dock) by the window class.

#[test]
fn the_desktop_entry_names_the_window_class_the_app_sets() {
    let desktop = include_str!("../../../../packaging/linux/orgzero.desktop");
    let class = desktop.lines().find_map(|l| l.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(en_app::APP_ID));
}
