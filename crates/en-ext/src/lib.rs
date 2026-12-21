//! Command registry and key-binding tables for the three presets (no GPUI).
//!
//! Command ids, M-x names, descriptions, menu places and every key string live here only.

const WS: &str = "Workspace";
const ED: &str = "OrgEditor";
const FILTER: &str = "SidebarFilter > Input";
const MB: &str = "Minibuffer > Input";
const SO: &str = "SearchOverlay > Input";
/// The find bar's input (plan 4).
pub const FIND: &str = "FindBar > Input";
/// The TODO fast-selection popup (plan 4).
pub const TODO_SELECT: &str = "TodoSelect";
/// The Settings page (plan 4): Page Up/Down scroll it.
pub const SETTINGS: &str = "SettingsPage";
/// The agenda tab (plan 7): single-key rows.
pub const AGENDA: &str = "Agenda";
/// The capture panel (plan 7), between `OrgEditor` and `Workspace`.
pub const CAPTURE_PANEL: &str = "CapturePanel";
/// The quick-capture window (#423/#425): the form's input; Esc hides, Tab shows the form, the template key
/// starts the `C-c <key>` switch.
pub const QUICK_CAPTURE: &str = "QuickCapture > Input";
/// The export reader (plan 11): single-key rows.
pub const EXPORT_PREVIEW: &str = "ExportPreview";
const NO_ACTION: &str = "zed::NoAction";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    #[default]
    Emacs,
    Windows,
    MacOs,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Emacs, Preset::Windows, Preset::MacOs];

    /// The settings value.
    pub fn id(self) -> &'static str {
        match self {
            Preset::Emacs => "emacs",
            Preset::Windows => "windows",
            Preset::MacOs => "macos",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Emacs => "Emacs",
            Preset::Windows => "Windows",
            Preset::MacOs => "macOS",
        }
    }

    /// The key-context tag of the preset's rows.
    pub fn tag(self) -> &'static str {
        match self {
            Preset::Emacs => "preset_emacs",
            Preset::Windows => "preset_windows",
            Preset::MacOs => "preset_macos",
        }
    }

    pub fn from_id(s: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.id() == s)
    }

    fn index(self) -> usize {
        match self {
            Preset::Emacs => 0,
            Preset::Windows => 1,
            Preset::MacOs => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Go,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    HasTab,
    CanGoBack,
    CanGoForward,
    /// A capture panel is open (plan 7).
    CaptureOpen,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    None,
    Sidebar,
    Properties,
    Stats,
    Markup,
    Zen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuPlace {
    pub menu: Menu,
    pub order: u16,
    pub label: &'static str,
    pub separator_before: bool,
    pub check: Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// `"editor::narrow_subtree"`; also the GPUI action name.
    pub id: &'static str,
    /// The M-x name (`"narrow-to-subtree"`), unique.
    pub name: &'static str,
    /// One line, for marginalia and the settings key table.
    pub description: &'static str,
    /// Listed by M-x.
    pub in_mx: bool,
    pub menu: Option<MenuPlace>,
    pub enabled: When,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub keys: &'static str,
    pub command: &'static str,
    pub context: &'static str,
}

const fn mp(menu: Menu, order: u16, label: &'static str, separator_before: bool, check: Check) -> Option<MenuPlace> {
    Some(MenuPlace { menu, order, label, separator_before, check })
}

const fn c(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    in_mx: bool,
    enabled: When,
    menu: Option<MenuPlace>,
) -> Command {
    Command { id, name, description, in_mx, menu, enabled }
}

use Check as K;
use Menu as M;
use When::{Always, CanGoBack, CanGoForward, HasTab};

static COMMANDS: &[Command] = &[
    // Editor
    c("editor::cycle_local", "org-cycle", "Cycle the fold state of the heading at point", true, Always, None),
    c("editor::cycle_global", "org-shifttab", "Cycle the fold state of the whole buffer", true, Always, None),
    c("editor::narrow_subtree", "narrow-to-subtree", "Narrow the view to the current subtree", true, Always, None),
    c("editor::widen", "widen", "Show the whole buffer again", true, Always, None),
    c("editor::up", "previous-line", "Move to the previous line", false, Always, None),
    c("editor::down", "next-line", "Move to the next line", false, Always, None),
    c("editor::left", "backward-char", "Move back one character", false, Always, None),
    c("editor::right", "forward-char", "Move forward one character", false, Always, None),
    c("editor::line_start", "beginning-of-line", "Move to the start of the line", false, Always, None),
    c("editor::line_end", "end-of-line", "Move to the end of the line", false, Always, None),
    c("editor::page_up", "scroll-down-command", "Move up one page", false, Always, None),
    c("editor::page_down", "scroll-up-command", "Move down one page", false, Always, None),
    c("editor::doc_start", "beginning-of-buffer", "Move to the start of the buffer", false, Always, None),
    c("editor::doc_end", "end-of-buffer", "Move to the end of the buffer", false, Always, None),
    c("editor::newline", "newline", "Insert a line break", false, Always, None),
    c("editor::delete_backward", "delete-backward-char", "Delete the character before the point", false, Always, None),
    c("editor::delete_forward", "delete-char", "Delete the character after the point", false, Always, None),
    c("editor::open_line", "open-line", "Insert a line break after the point", true, Always, None),
    c("editor::kill_line", "kill-line", "Kill to the end of the line", true, Always, None),
    c("editor::kill_word", "kill-word", "Kill the next word", true, Always, None),
    c("editor::backward_kill_word", "backward-kill-word", "Kill the previous word", true, Always, None),
    c("editor::word_left", "backward-word", "Move back one word", false, Always, None),
    c("editor::word_right", "forward-word", "Move forward one word", false, Always, None),
    c("editor::set_mark", "set-mark-command", "Set the mark at the point", true, Always, None),
    c("editor::exchange_point_and_mark", "exchange-point-and-mark", "Swap the point and the mark", true, Always, None),
    c("editor::keyboard_quit", "keyboard-quit", "Cancel the mark or the pending command", true, Always, None),
    c("editor::select_left", "select-backward-char", "Extend the selection one character back", false, Always, None),
    c("editor::select_right", "select-forward-char", "Extend the selection one character forward", false, Always, None),
    c("editor::select_up", "select-previous-line", "Extend the selection one line up", false, Always, None),
    c("editor::select_down", "select-next-line", "Extend the selection one line down", false, Always, None),
    c("editor::select_line_start", "select-beginning-of-line", "Extend the selection to the start of the line", false, Always, None),
    c("editor::select_line_end", "select-end-of-line", "Extend the selection to the end of the line", false, Always, None),
    c("editor::select_word_left", "select-backward-word", "Extend the selection one word back", false, Always, None),
    c("editor::select_word_right", "select-forward-word", "Extend the selection one word forward", false, Always, None),
    c("editor::select_doc_start", "select-beginning-of-buffer", "Extend the selection to the start of the buffer", false, Always, None),
    c("editor::select_doc_end", "select-end-of-buffer", "Extend the selection to the end of the buffer", false, Always, None),
    c("editor::shift_left", "org-shiftleft", "Org: previous TODO state, or move the selection left", true, Always, None),
    c("editor::shift_right", "org-shiftright", "Org: next TODO state, or move the selection right", true, Always, None),
    c("editor::shift_control_left", "org-shiftcontrolleft", "Org: previous TODO keyword set", true, Always, None),
    c("editor::shift_control_right", "org-shiftcontrolright", "Org: next TODO keyword set", true, Always, None),
    c("editor::todo", "org-todo", "Change the TODO state of the heading at point", true, Always, None),
    c("editor::edit_todo_keywords", "set-file-todo-keywords", "Edit the #+TODO line of this file", true, Always, None),
    c("editor::yank_pop", "yank-pop", "Replace the yanked text with an older kill", true, Always, None),
    c("editor::find_backward", "isearch-backward", "Search backward in this buffer", true, Always, None),
    c("editor::undo", "undo", "Undo the last edit", true, HasTab, mp(M::Edit, 10, "Undo", false, K::None)),
    c("editor::redo", "undo-redo", "Redo the last undone edit", true, HasTab, mp(M::Edit, 15, "Redo", false, K::None)),
    c("editor::cut", "kill-region", "Cut the selection", true, HasTab, mp(M::Edit, 20, "Cut", true, K::None)),
    c("editor::copy", "kill-ring-save", "Copy the selection", true, HasTab, mp(M::Edit, 30, "Copy", false, K::None)),
    c("editor::paste", "yank", "Paste the last kill or the clipboard", true, HasTab, mp(M::Edit, 40, "Paste", false, K::None)),
    c("editor::select_all", "mark-whole-buffer", "Select the whole buffer", true, HasTab, mp(M::Edit, 50, "Select All", false, K::None)),
    c("editor::find", "isearch-forward", "Search forward in this buffer", true, HasTab, mp(M::Edit, 55, "Find", true, K::None)),
    c("editor::promote", "org-do-promote", "Org: promote the heading at point", true, Always, None),
    c("editor::demote", "org-do-demote", "Org: demote the heading at point", true, Always, None),
    c("editor::promote_subtree", "org-promote-subtree", "Promote the subtree at point", true, HasTab, mp(M::Edit, 76, "Promote Subtree", false, K::None)),
    c("editor::demote_subtree", "org-demote-subtree", "Demote the subtree at point", true, HasTab, mp(M::Edit, 78, "Demote Subtree", false, K::None)),
    c("editor::move_subtree_up", "org-move-subtree-up", "Move the subtree above its previous sibling", true, HasTab, mp(M::Edit, 72, "Move Subtree Up", false, K::None)),
    c("editor::move_subtree_down", "org-move-subtree-down", "Move the subtree below its next sibling", true, HasTab, mp(M::Edit, 74, "Move Subtree Down", false, K::None)),
    c("editor::insert_heading", "org-insert-item-or-heading", "Insert a list item on an item, else a heading after the current subtree", true, HasTab, mp(M::Edit, 70, "New Heading", true, K::None)),
    c("editor::insert_heading_always", "org-insert-heading-respect-content", "Insert a heading after the current subtree, even on a list item", true, Always, None),
    c("editor::insert_todo_heading", "org-insert-todo-heading-respect-content", "Insert a TODO heading after the current subtree", true, Always, None),
    c("editor::refile", "org-refile", "Move the subtree to another heading", true, HasTab, mp(M::Edit, 80, "Refile\u{2026}", false, K::None)),
    c("editor::ctrl_c_ctrl_c", "org-ctrl-c-ctrl-c", "Org: tick the checkbox, realign the table or update the cookie at point", true, HasTab, mp(M::Edit, 82, "Tick / Realign", true, K::None)),
    c("editor::toggle_checkbox", "org-toggle-checkbox", "Org: toggle the checkbox of the item at point", true, Always, None),
    c("editor::ctrl_c_minus", "org-ctrl-c-minus", "Org: cycle the list bullet, or add a table rule", true, Always, None),
    c("editor::timestamp", "org-timestamp", "Org: insert an active timestamp, or edit the one at point", true, HasTab, mp(M::Edit, 84, "Insert Timestamp\u{2026}", false, K::None)),
    c("editor::timestamp_inactive", "org-timestamp-inactive", "Org: insert an inactive timestamp", true, Always, None),
    c("editor::schedule", "org-schedule", "Org: schedule the heading at point", true, HasTab, mp(M::Edit, 86, "Schedule\u{2026}", false, K::None)),
    c("editor::deadline", "org-deadline", "Org: set the deadline of the heading at point", true, HasTab, mp(M::Edit, 88, "Deadline\u{2026}", false, K::None)),
    c("org::set_tags", "org-set-tags", "Set tags on heading", true, HasTab, mp(M::Edit, 90, "Set Tags\u{2026}", true, K::None)),
    c("org::set_property", "org-set-property", "Set property on heading", true, HasTab, mp(M::Edit, 92, "Set Property\u{2026}", false, K::None)),
    c("org::delete_property", "org-delete-property", "Delete property on heading", true, HasTab, mp(M::Edit, 94, "Delete Property\u{2026}", false, K::None)),
    c("org::archive_subtree", "org-archive-subtree", "Archive subtree", true, HasTab, mp(M::Edit, 96, "Archive Subtree", true, K::None)),
    c("org::clock_in", "org-clock-in", "Clock in on heading", true, HasTab, mp(M::Edit, 98, "Clock In", true, K::None)),
    c("org::clock_out", "org-clock-out", "Clock out", true, HasTab, mp(M::Edit, 100, "Clock Out", false, K::None)),
    c("org::clock_cancel", "org-clock-cancel", "Cancel open clock", true, HasTab, None),
    c("editor::remove_schedule", "org-remove-schedule", "Org: remove the SCHEDULED stamp of the heading at point", true, Always, None),
    c("editor::remove_deadline", "org-remove-deadline", "Org: remove the DEADLINE stamp of the heading at point", true, Always, None),
    c("editor::priority", "org-priority", "Org: set the priority of the heading at point", true, Always, None),
    c("editor::shift_up", "org-shiftup", "Org: raise the priority or the timestamp field, or move the selection up", true, Always, None),
    c("editor::shift_down", "org-shiftdown", "Org: lower the priority or the timestamp field, or move the selection down", true, Always, None),
    c("editor::table_create", "org-table-create-or-convert-from-region", "Org: make a table, or convert the region to one", true, Always, None),
    c("editor::shift_meta_up", "org-shiftmetaup", "Org: delete the table row at point", true, Always, None),
    c("editor::shift_meta_down", "org-shiftmetadown", "Org: insert a table row above point", true, Always, None),
    c("editor::table_hline_move", "org-table-hline-and-move", "Org: insert a table rule and move below it", true, Always, None),
    c("editor::follow_link", "org-open-at-point", "Follow the link at point", true, HasTab, mp(M::Go, 25, "Follow Link", false, K::None)),
    // Workspace, part B
    c(
        "mb::execute_command",
        "execute-extended-command",
        "Run a command by name",
        true,
        Always,
        mp(M::Go, 50, "Execute Command", true, K::None),
    ),
    c(
        "search::text",
        "search-text",
        "Search the text of all files",
        true,
        Always,
        mp(M::Edit, 60, "Find in Files", false, K::None),
    ),
    c(
        "search::headings",
        "search-headings",
        "Search headings across files",
        true,
        Always,
        mp(M::Go, 30, "Go to Heading", true, K::None),
    ),
    c("search::files", "search-files", "Search files by name", true, Always, mp(M::Go, 40, "Go to File", false, K::None)),
    c("mb::switch_buffer", "switch-to-buffer", "Switch to an open tab", true, Always, mp(M::Go, 45, "Switch Tab", false, K::None)),
    c("mb::find_file", "find-file", "Open a file by path", true, Always, None),
    c("mb::open_folder", "open-folder", "Open a folder by path", true, Always, None),
    c("mb::consult_line", "consult-line", "Jump to a line of this buffer", true, HasTab, None),
    c("mb::consult_outline", "consult-outline", "Jump to a heading of this buffer", true, HasTab, None),
    c("mb::load_theme", "load-theme", "Choose a colour theme", true, Always, None),
    c("mb::describe_key", "describe-key", "Show the command bound to a key", true, Always, None),
    c("mb::describe_command", "describe-command", "Show a command and its keys", true, Always, None),
    c("mb::customize_variable", "customize-variable", "Change a setting", true, Always, None),
    // Workspace, app
    c("app::open_file", "open-file-dialog", "Open files with the system dialog", true, Always, mp(M::File, 10, "Open File\u{2026}", false, K::None)),
    c("app::open_folder", "open-folder-dialog", "Open a folder with the system dialog", true, Always, mp(M::File, 20, "Open Folder\u{2026}", false, K::None)),
    c("app::capture", "org-capture", "Capture a new entry from a template", true, Always, mp(M::File, 20, "Capture\u{2026}", true, K::None)),
    c("app::capture_select", "org-capture-select", "Choose a capture template, then capture", true, Always, None),
    c("app::agenda", "org-agenda", "Open the agenda dispatcher", true, Always, mp(M::Go, 30, "Agenda", false, K::None)),
    c("app::agenda_week", "org-agenda-list", "Open the week agenda", true, Always, None),
    c("app::todo_list", "org-todo-list", "List all TODO entries", true, Always, mp(M::Go, 32, "All TODOs", false, K::None)),
    c("app::tags_view", "org-tags-view", "List the entries that match a tags/property/TODO query", true, Always, None),
    c("app::close_tab", "close-tab", "Close the current tab", true, HasTab, mp(M::File, 30, "Close Tab", false, K::None)),
    c("app::save", "save-buffer", "Save the current file", true, HasTab, mp(M::File, 25, "Save", true, K::None)),
    c("file::reload", "revert-buffer", "Reload the current file from disk", true, HasTab, mp(M::File, 27, "Reload File", false, K::None)),
    c("file::refresh_folder", "refresh-folder", "Refresh the folder index and reload unchanged open files from disk", true, Always, mp(M::File, 28, "Refresh Folder", false, K::None)),
    // Export (plan 11)
    c("app::export_preview", "org-export-preview", "Preview and export the current file", true, HasTab, mp(M::File, 36, "Reader / Export Preview\u{2026}", true, K::None)),
    c("app::export_markdown", "org-export-to-markdown", "Export the current file to Markdown", true, HasTab, mp(M::File, 37, "Export as Markdown\u{2026}", false, K::None)),
    c("app::export_html", "org-export-to-html", "Export the current file to HTML", true, HasTab, mp(M::File, 37, "Export as HTML\u{2026}", false, K::None)),
    c("app::export_pdf", "org-export-to-pdf", "Export the current file to PDF", true, HasTab, mp(M::File, 37, "Export as PDF\u{2026}", false, K::None)),
    c("app::export_docx", "org-export-to-docx", "Export the current file to a Word document", true, HasTab, mp(M::File, 37, "Export as Word\u{2026}", false, K::None)),
    c("app::export_epub", "org-export-to-epub", "Export the current file to EPUB", true, HasTab, mp(M::File, 37, "Export as EPUB\u{2026}", false, K::None)),
    c("app::export_pin_template", "export-pin-template", "Write the chosen export template into the file", true, HasTab, None),
    c("app::new_from_template", "new-from-template", "Start a new document from an export template", true, Always, mp(M::File, 22, "New from Template\u{2026}", false, K::None)),
    c("app::sample_documents", "sample-documents", "Open a sample document of an export template", true, Always, mp(M::Help, 15, "Sample Documents", false, K::None)),
    c("preview::template_pick", "export-preview-template", "Choose the template of the preview", true, HasTab, None),
    c("preview::export", "export-preview-export", "Export what the preview shows", true, HasTab, None),
    c("preview::format_next", "export-preview-next-format", "Switch the preview to the next format", true, HasTab, None),
    c("preview::contents", "export-preview-contents", "Show the contents of the preview", true, HasTab, None),
    c("preview::jump_to_source", "export-preview-jump-to-source", "Go to the source of the page", true, HasTab, None),
    c("preview::zoom_in", "export-preview-zoom-in", "Zoom the preview in", true, HasTab, None),
    c("preview::zoom_out", "export-preview-zoom-out", "Zoom the preview out", true, HasTab, None),
    c("preview::zoom_width", "export-preview-fit-width", "Fit the page width", true, HasTab, None),
    c("preview::zoom_page", "export-preview-fit-page", "Fit the whole page", true, HasTab, None),
    c("preview::page_down", "export-preview-next-page", "Next page of the preview", true, HasTab, None),
    c("preview::page_up", "export-preview-previous-page", "Previous page of the preview", true, HasTab, None),
    c("preview::first_page", "export-preview-first-page", "First page of the preview", true, HasTab, None),
    c("preview::last_page", "export-preview-last-page", "Last page of the preview", true, HasTab, None),
    c("preview::close", "export-preview-quit", "Close the preview", true, HasTab, None),
    c("app::reveal_in_file_manager", "reveal-in-file-manager", "Show the current file in the system file manager", true, HasTab, None),
    c("app::icon_and_colour", "set-icon-and-colour", "Choose an icon and colour for the current file", true, HasTab, None),
    c("app::heading_icon_and_colour", "set-heading-icon-and-colour", "Choose an icon and colour for the heading at point", true, HasTab, None),
    c("app::save_anyway", "save-anyway", "Save although Emacs has the file locked", true, HasTab, None),
    c("app::keep_mine", "keep-mine", "Overwrite the file on disk with this buffer", true, HasTab, None),
    c("app::take_theirs", "take-theirs", "Reload the file from disk, dropping this buffer", true, HasTab, None),
    c("app::show_both", "show-both", "Open the disk version next to this buffer", true, HasTab, None),
    c("app::close_file", "close-deleted-file", "Close every tab of a file deleted on disk", true, HasTab, None),
    c("app::settings", "settings", "Open the settings page", true, Always, mp(M::File, 40, "Settings", true, K::None)),
    c("app::quit", "quit", "Quit the application", true, Always, mp(M::File, 50, "Quit", true, K::None)),
    c("app::toggle_sidebar", "toggle-sidebar", "Show or hide the sidebar", true, Always, mp(M::View, 10, "Sidebar", false, K::Sidebar)),
    c("editor::recenter", "recenter", "Scroll so the caret's line is centred, then at the top, then at the bottom", true, Always, mp(M::View, 15, "Recenter", false, K::None)),
    c("app::toggle_properties", "toggle-properties-panel", "Show or hide the properties panel", true, Always, mp(M::View, 20, "Properties Panel", false, K::Properties)),
    c("app::toggle_stats", "toggle-stats-panel", "Show or hide writing stats in the properties panel", true, Always, mp(M::View, 25, "Writing Stats", false, K::Stats)),
    c("app::toggle_markup", "toggle-show-markup", "Show or hide Org markup characters", true, Always, mp(M::View, 30, "Show Markup", false, K::Markup)),
    c("app::toggle_zen", "toggle-zen", "Enter or leave zen mode", true, Always, mp(M::View, 40, "Zen", false, K::Zen)),
    c("app::toggle_menu_bar", "menu-bar-mode", "Show or hide the menu titles in the title bar", true, Always, None),
    c("app::motion_reduce_toggle", "motion-reduce-toggle", "Switch animations between full and reduced", true, Always, mp(M::File, 41, "Reduce Motion", false, K::None)),
    // Out of M-x while the library view is hidden (`en_app::settings::LIBRARY_VIEW_SHOWN`).
    c("app::toggle_sidebar_view", "toggle-sidebar-view", "Switch the sidebar between the file tree and the library", false, Always, None),
    c("app::leave_zen", "app-leave-zen", "Leave zen mode", false, Always, None),
    c("app::back", "go-back", "Go back in the navigation history", true, CanGoBack, mp(M::Go, 10, "Back", false, K::None)),
    c("app::forward", "go-forward", "Go forward in the navigation history", true, CanGoForward, mp(M::Go, 20, "Forward", false, K::None)),
    c("app::move_file", "move-file", "Move the current file to another folder", true, HasTab, mp(M::File, 35, "Move File\u{2026}", false, K::None)),
    c("app::links_to_moved", "list-links-to-moved-file", "List file: links that still point to a moved file's old place", true, Always, None),
    c("app::next_tab", "next-tab", "Switch to the next tab", true, HasTab, None),
    c("app::prev_tab", "previous-tab", "Switch to the previous tab", true, HasTab, None),
    c("app::menu_bar_open", "menu-bar-open", "Open the menu bar", true, Always, None),
    c("app::menu_file", "app-menu-file", "Open the File menu", false, Always, None),
    c("app::menu_edit", "app-menu-edit", "Open the Edit menu", false, Always, None),
    c("app::menu_view", "app-menu-view", "Open the View menu", false, Always, None),
    c("app::menu_go", "app-menu-go", "Open the Go menu", false, Always, None),
    c("app::menu_help", "app-menu-help", "Open the Help menu", false, Always, None),
    c("app::describe_bindings", "describe-bindings", "Show all keyboard shortcuts", true, Always, mp(M::Help, 10, "Keyboard Shortcuts", false, K::None)),
    c("app::about", "about", "About Org Mode Zero", true, Always, mp(M::Help, 20, "About", false, K::None)),
    c("app::clear_filter", "clear-filter", "Clear the sidebar filter", false, Always, None),
    // Panes (plan 10)
    c("pane::split_below", "split-window-below", "Split the pane, with the new one below", true, Always, mp(M::View, 50, "Split Below", true, K::None)),
    c("pane::split_right", "split-window-right", "Split the pane, with the new one to the right", true, Always, mp(M::View, 60, "Split Right", false, K::None)),
    c("pane::delete", "delete-window", "Close this pane, keeping its tabs", true, Always, mp(M::View, 70, "Close Pane", false, K::None)),
    c("pane::only", "delete-other-windows", "Close every other pane, keeping their tabs", true, Always, mp(M::View, 80, "Only This Pane", false, K::None)),
    c("pane::other", "other-window", "Move to the next pane", true, Always, mp(M::View, 90, "Next Pane", false, K::None)),
    c("pane::find_file_other", "find-file-other-window", "Open a file by path in the other pane", true, Always, None),
    c("pane::switch_buffer_other", "switch-to-buffer-other-window", "Show an open buffer in the other pane", true, Always, None),
    c("pane::enlarge", "enlarge-window", "Make this pane taller", true, Always, None),
    c("pane::enlarge_h", "enlarge-window-horizontally", "Make this pane wider", true, Always, None),
    c("pane::shrink_h", "shrink-window-horizontally", "Make this pane narrower", true, Always, None),
    c("pane::balance", "balance-windows", "Make the panes of every split equal", true, Always, None),
    c("pane::outline", "outline-pane", "Show an outline pane that follows the caret", true, Always, mp(M::View, 100, "Outline Pane", true, K::None)),
    c("pane::agenda", "agenda-pane", "Show the agenda in its own pane", true, Always, mp(M::View, 110, "Agenda Pane", false, K::None)),
    // Capture panel and agenda tab (plan 7)
    c("capture::finalize", "org-capture-finalize", "Finish the capture and file it", true, When::CaptureOpen, None),
    c("capture::refile", "org-capture-refile", "Finish the capture and refile it to a heading", true, When::CaptureOpen, None),
    c("capture::abort", "org-capture-kill", "Abort the capture", true, When::CaptureOpen, None),
    c("agenda::jump", "agenda-jump", "Jump to the entry on this agenda line", false, Always, None),
    c("agenda::jump_other", "agenda-jump-other", "Show the entry on this agenda line in another place", false, Always, None),
    c("agenda::todo", "agenda-todo", "Change the TODO state of the entry on this line", false, Always, None),
    c("agenda::forward", "agenda-later", "Move the agenda forward by its span", false, Always, None),
    c("agenda::back", "agenda-earlier", "Move the agenda back by its span", false, Always, None),
    c("agenda::today", "agenda-goto-today", "Go to today", false, Always, None),
    c("agenda::day", "agenda-day-view", "Show one day", false, Always, None),
    c("agenda::week", "agenda-week-view", "Show one week", false, Always, None),
    c("agenda::month", "agenda-month-view", "Show one month", false, Always, None),
    c("agenda::refresh", "agenda-redo", "Rebuild the agenda", false, Always, None),
    c("agenda::filter", "agenda-filter", "Filter the agenda lines", false, Always, None),
    c("agenda::clear_filter", "agenda-filter-clear", "Clear the agenda filter", false, Always, None),
    c("agenda::next", "agenda-next-line", "Move to the next agenda line", false, Always, None),
    c("agenda::previous", "agenda-previous-line", "Move to the previous agenda line", false, Always, None),
    c("agenda::close", "agenda-quit", "Close the agenda tab", false, Always, None),
    // Quick-capture window
    c("quick::hide", "quick-capture-hide", "Hide the quick capture window, keeping its draft", false, Always, None),
    c("quick::expand", "quick-capture-expand", "Show the whole quick capture form", false, Always, None),
    c("quick::template", "quick-capture-template", "Switch the quick capture template: the next key names it", false, Always, None),
    // Minibuffer-local
    c("mb::next", "mb-next", "Next candidate", false, Always, None),
    c("mb::prev", "mb-prev", "Previous candidate", false, Always, None),
    c("mb::page_down", "mb-page-down", "Candidates page down", false, Always, None),
    c("mb::page_up", "mb-page-up", "Candidates page up", false, Always, None),
    c("mb::first", "mb-first", "First candidate", false, Always, None),
    c("mb::last", "mb-last", "Last candidate", false, Always, None),
    c("mb::insert", "mb-insert", "Insert the candidate into the prompt", false, Always, None),
    c("mb::accept", "mb-accept", "Accept the candidate", false, Always, None),
    c("mb::accept_input", "mb-accept-input", "Accept the text as typed", false, Always, None),
    c("mb::quit", "mb-quit", "Leave the minibuffer", false, Always, None),
    c("mb::history_prev", "mb-history-prev", "Previous history entry", false, Always, None),
    c("mb::history_next", "mb-history-next", "Next history entry", false, Always, None),
    c("mb::embark_act", "mb-embark-act", "Act on the candidate", false, Always, None),
    c("mb::embark_collect", "mb-embark-collect", "Collect the candidates", false, Always, None),
    c("mb::backspace", "mb-backspace", "Delete the character before the cursor", false, Always, None),
    // Find bar and TODO popup
    c("find::next", "find-next", "Next match", false, Always, None),
    c("find::prev", "find-prev", "Previous match", false, Always, None),
    c("find::accept", "find-accept", "Leave the search at the match", false, Always, None),
    c("find::cancel", "find-cancel", "Leave the search and restore the point", false, Always, None),
    c("todo::clear", "todo-clear", "Clear the TODO state", false, Always, None),
    c("todo::cancel", "todo-cancel", "Close the TODO selection", false, Always, None),
    c("settings::page_down", "settings-page-down", "Scroll the Settings page down", false, Always, None),
    c("settings::page_up", "settings-page-up", "Scroll the Settings page up", false, Always, None),
    // Search overlay
    c("search::next", "search-next", "Next result", false, Always, None),
    c("search::prev", "search-prev", "Previous result", false, Always, None),
    c("search::open", "search-open", "Open the result", false, Always, None),
    c("search::close", "search-close", "Close the search", false, Always, None),
    c("search::next_source", "search-next-source", "Next search source", false, Always, None),
    c("search::prev_source", "search-prev-source", "Previous search source", false, Always, None),
];

pub fn commands() -> &'static [Command] {
    COMMANDS
}

pub fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

pub fn command_by_name(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// Commands with a menu place in `m`, by `order`.
pub fn menu_items(m: Menu) -> Vec<&'static Command> {
    let mut v: Vec<&'static Command> = COMMANDS.iter().filter(|c| c.menu.as_ref().is_some_and(|p| p.menu == m)).collect();
    v.sort_by_key(|c| c.menu.as_ref().map_or(0, |p| p.order));
    v
}

/// One command's rows: the keys per preset (`[emacs, windows, macos]`), first key is the label.
struct Row {
    command: &'static str,
    context: &'static str,
    keys: [&'static [&'static str]; 3],
}

const fn r(command: &'static str, context: &'static str, keys: [&'static [&'static str]; 3]) -> Row {
    Row { command, context, keys }
}

const NONE: &[&str] = &[];

static ROWS: &[Row] = &[
    // Editor
    r("editor::cycle_local", ED, [&["tab"], &["tab"], &["tab"]]),
    r("editor::cycle_global", ED, [&["shift-tab"], &["shift-tab"], &["shift-tab"]]),
    r("editor::promote", ED, [&["alt-left"], NONE, NONE]),
    r("editor::demote", ED, [&["alt-right"], NONE, NONE]),
    r("editor::promote_subtree", ED, [&["alt-shift-left"], &["alt-shift-left"], &["ctrl-cmd-left"]]),
    r("editor::demote_subtree", ED, [&["alt-shift-right"], &["alt-shift-right"], &["ctrl-cmd-right"]]),
    r("editor::move_subtree_up", ED, [&["alt-up", "alt-k"], &["alt-shift-up"], &["ctrl-cmd-up"]]),
    r("editor::move_subtree_down", ED, [&["alt-down", "alt-j"], &["alt-shift-down"], &["ctrl-cmd-down"]]),
    r("editor::insert_heading", ED, [&["ctrl-enter"], &["ctrl-enter"], &["cmd-enter"]]),
    r("editor::insert_heading_always", ED, [&["ctrl-c enter"], NONE, NONE]),
    r("editor::insert_todo_heading", ED, [&["ctrl-shift-enter", "alt-shift-enter"], &["ctrl-shift-enter"], &["cmd-shift-enter"]]),
    r("editor::refile", ED, [&["ctrl-c ctrl-w"], &["ctrl-shift-r"], &["ctrl-c ctrl-w"]]),
    r("editor::follow_link", ED, [&["ctrl-c ctrl-o"], &["f12"], &["ctrl-c ctrl-o"]]),
    r("editor::narrow_subtree", ED, [&["ctrl-x n s"], &["ctrl-shift-n"], &["ctrl-x n s"]]),
    r("editor::widen", ED, [&["ctrl-x n w"], &["ctrl-shift-w"], &["ctrl-x n w"]]),
    r("editor::recenter", ED, [&["ctrl-l"], &["ctrl-l"], &["ctrl-l"]]),
    r("editor::up", ED, [&["up", "ctrl-p"], &["up"], &["up"]]),
    r("editor::down", ED, [&["down", "ctrl-n"], &["down"], &["down"]]),
    r("editor::left", ED, [&["left", "ctrl-b"], &["left"], &["left"]]),
    r("editor::right", ED, [&["right", "ctrl-f"], &["right"], &["right"]]),
    r("editor::line_start", ED, [&["home", "ctrl-a"], &["home"], &["home", "cmd-left"]]),
    r("editor::line_end", ED, [&["end", "ctrl-e"], &["end"], &["end", "cmd-right"]]),
    r("editor::page_up", ED, [&["pageup", "alt-v"], &["pageup"], &["pageup"]]),
    r("editor::page_down", ED, [&["pagedown", "ctrl-v"], &["pagedown"], &["pagedown"]]),
    r("editor::doc_start", ED, [&["ctrl-home", "alt-<"], &["ctrl-home"], &["cmd-up"]]),
    r("editor::doc_end", ED, [&["ctrl-end", "alt->"], &["ctrl-end"], &["cmd-down"]]),
    r("editor::newline", ED, [&["enter"], &["enter"], &["enter"]]),
    r("editor::delete_backward", ED, [&["backspace"], &["backspace", "shift-backspace"], &["backspace"]]),
    r("editor::delete_forward", ED, [&["delete", "ctrl-d"], &["delete"], &["delete", "ctrl-d"]]),
    r("editor::open_line", ED, [&["ctrl-o"], NONE, NONE]),
    r("editor::kill_line", ED, [&["ctrl-k"], NONE, &["ctrl-k"]]),
    r("editor::kill_word", ED, [&["alt-d"], &["ctrl-delete"], &["alt-delete"]]),
    r("editor::backward_kill_word", ED, [&["alt-backspace", "ctrl-backspace"], &["ctrl-backspace"], &["alt-backspace"]]),
    r("editor::word_left", ED, [&["alt-b", "ctrl-left"], &["ctrl-left"], &["alt-left"]]),
    r("editor::word_right", ED, [&["alt-f", "ctrl-right"], &["ctrl-right"], &["alt-right"]]),
    r("editor::set_mark", ED, [&["ctrl-space"], NONE, NONE]),
    r("editor::exchange_point_and_mark", ED, [&["ctrl-x ctrl-x"], NONE, NONE]),
    r("editor::keyboard_quit", ED, [&["ctrl-g"], NONE, NONE]),
    r("editor::select_left", ED, [NONE, &["shift-left"], &["shift-left"]]),
    r("editor::select_right", ED, [NONE, &["shift-right"], &["shift-right"]]),
    r("editor::select_up", ED, [NONE, &["shift-up"], &["shift-up"]]),
    r("editor::select_down", ED, [NONE, &["shift-down"], &["shift-down"]]),
    r("editor::select_line_start", ED, [&["shift-home"], &["shift-home"], &["shift-home", "cmd-shift-left"]]),
    r("editor::select_line_end", ED, [&["shift-end"], &["shift-end"], &["shift-end", "cmd-shift-right"]]),
    r("editor::select_word_left", ED, [&["alt-shift-b"], &["ctrl-shift-left"], &["alt-shift-left"]]),
    r("editor::select_word_right", ED, [&["alt-shift-f"], &["ctrl-shift-right"], &["alt-shift-right"]]),
    r("editor::select_doc_start", ED, [&["ctrl-shift-home"], &["ctrl-shift-home"], &["cmd-shift-up"]]),
    r("editor::select_doc_end", ED, [&["ctrl-shift-end"], &["ctrl-shift-end"], &["cmd-shift-down"]]),
    r("editor::shift_left", ED, [&["shift-left"], &["ctrl-alt-left"], NONE]),
    r("editor::shift_right", ED, [&["shift-right"], &["ctrl-alt-right"], NONE]),
    r("editor::shift_up", ED, [&["shift-up"], &["ctrl-alt-up"], NONE]),
    r("editor::shift_down", ED, [&["shift-down"], &["ctrl-alt-down"], NONE]),
    r("editor::shift_meta_up", ED, [&["alt-shift-up"], NONE, NONE]),
    r("editor::shift_meta_down", ED, [&["alt-shift-down"], NONE, NONE]),
    r("editor::ctrl_c_ctrl_c", ED, [&["ctrl-c ctrl-c"], &["ctrl-alt-c"], &["ctrl-c ctrl-c"]]),
    r("editor::toggle_checkbox", ED, [&["ctrl-c ctrl-x ctrl-b"], NONE, NONE]),
    r("editor::ctrl_c_minus", ED, [&["ctrl-c -"], &["ctrl-alt--"], &["ctrl-c -"]]),
    r("editor::timestamp", ED, [&["ctrl-c ."], &["ctrl-alt-."], &["ctrl-c ."]]),
    r("editor::timestamp_inactive", ED, [&["ctrl-c !", "ctrl-c shift-1"], &["ctrl-alt-shift-.", "ctrl-alt->"], &["ctrl-c !", "ctrl-c shift-1"]]),
    r("editor::schedule", ED, [&["ctrl-c ctrl-s"], &["ctrl-alt-s"], &["ctrl-c ctrl-s"]]),
    r("editor::deadline", ED, [&["ctrl-c ctrl-d"], &["ctrl-alt-d"], &["ctrl-c ctrl-d"]]),
    r("org::set_tags", ED, [&["ctrl-c ctrl-q"], &["ctrl-alt-q"], &["ctrl-c ctrl-q"]]),
    r("org::set_property", ED, [&["ctrl-c ctrl-x p"], &["ctrl-alt-shift-p"], &["ctrl-c ctrl-x p"]]),
    r("org::delete_property", ED, [&["ctrl-c ctrl-x d"], &["ctrl-alt-shift-d"], &["ctrl-c ctrl-x d"]]),
    r("org::archive_subtree", ED, [&["ctrl-c ctrl-x ctrl-a"], &["ctrl-alt-shift-a"], &["ctrl-c ctrl-x ctrl-a"]]),
    r("org::clock_in", ED, [&["ctrl-c ctrl-x ctrl-i"], &["ctrl-alt-shift-i"], &["ctrl-c ctrl-x ctrl-i"]]),
    r("org::clock_out", ED, [&["ctrl-c ctrl-x ctrl-o"], &["ctrl-alt-shift-o"], &["ctrl-c ctrl-x ctrl-o"]]),
    r("org::clock_cancel", ED, [&["ctrl-c ctrl-x ctrl-q"], &["ctrl-alt-shift-q"], &["ctrl-c ctrl-x ctrl-q"]]),
    r("editor::priority", ED, [&["ctrl-c ,"], &["ctrl-alt-p"], &["ctrl-c ,"]]),
    r("editor::table_create", ED, [&["ctrl-c |", "ctrl-c shift-\\"], &["ctrl-alt-t"], &["ctrl-c |", "ctrl-c shift-\\"]]),
    r("editor::table_hline_move", ED, [&["ctrl-c alt-enter"], NONE, NONE]),
    r("editor::shift_control_left", ED, [&["ctrl-shift-left"], NONE, NONE]),
    r("editor::shift_control_right", ED, [&["ctrl-shift-right"], NONE, NONE]),
    r("editor::todo", ED, [&["ctrl-c ctrl-t"], &["ctrl-shift-t"], &["ctrl-c ctrl-t"]]),
    r("editor::undo", ED, [&["ctrl-/", "ctrl-x u"], &["ctrl-z"], &["cmd-z"]]),
    r("editor::redo", ED, [&["ctrl-?", "ctrl-shift-/"], &["ctrl-y", "ctrl-shift-z"], &["cmd-shift-z"]]),
    r("editor::cut", ED, [&["ctrl-w"], &["ctrl-x", "shift-delete"], &["cmd-x"]]),
    r("editor::copy", ED, [&["alt-w"], &["ctrl-c"], &["cmd-c"]]),
    r("editor::paste", ED, [&["ctrl-y"], &["ctrl-v"], &["cmd-v"]]),
    r("editor::yank_pop", ED, [&["alt-y"], NONE, NONE]),
    r("editor::select_all", ED, [&["ctrl-x h"], &["ctrl-a"], &["cmd-a"]]),
    r("editor::find", ED, [&["ctrl-s"], &["ctrl-f"], &["cmd-f"]]),
    r("editor::find_backward", ED, [&["ctrl-r"], NONE, NONE]),
    // Workspace
    r("mb::execute_command", WS, [&["alt-x"], &["ctrl-shift-p", "alt-x"], &["cmd-shift-p"]]),
    r("search::text", WS, [&["ctrl-\\"], &["ctrl-shift-f"], &["cmd-shift-f"]]),
    r("search::headings", WS, [&["alt-r"], &["ctrl-t"], &["cmd-t"]]),
    r("search::files", WS, [&["ctrl-c s"], &["ctrl-p"], &["cmd-p"]]),
    r("mb::switch_buffer", WS, [&["ctrl-x b"], NONE, NONE]),
    r("mb::find_file", WS, [&["ctrl-x ctrl-f"], NONE, NONE]),
    r("mb::open_folder", WS, [&["ctrl-x d"], NONE, NONE]),
    r("mb::consult_line", WS, [&["alt-g l"], NONE, NONE]),
    r("mb::consult_outline", WS, [&["alt-g o"], NONE, NONE]),
    r("mb::describe_key", WS, [&["ctrl-h k"], NONE, NONE]),
    r("mb::describe_command", WS, [&["ctrl-h x"], NONE, NONE]),
    r("app::open_file", WS, [NONE, &["ctrl-o"], &["cmd-o"]]),
    r("app::open_folder", WS, [&["ctrl-shift-o"], &["ctrl-shift-o"], &["cmd-shift-o"]]),
    r("app::agenda", WS, [&["ctrl-c a"], &["ctrl-shift-a"], &["ctrl-cmd-a"]]),
    r("app::agenda_week", WS, [NONE, NONE, NONE]),
    r("app::todo_list", WS, [NONE, NONE, NONE]),
    r("app::tags_view", WS, [NONE, NONE, NONE]),
    r("app::capture", WS, [&["ctrl-c c"], &["ctrl-shift-c"], &["ctrl-cmd-c"]]),
    r("app::capture_select", WS, [NONE, NONE, NONE]),
    r("app::close_tab", WS, [&["ctrl-x k"], &["ctrl-w"], &["cmd-w"]]),
    r("app::save", WS, [&["alt-s", "ctrl-x ctrl-s"], &["ctrl-s"], &["cmd-s"]]),
    r("file::reload", WS, [&["ctrl-c r"], &["ctrl-r"], &["cmd-r"]]),
    r("file::refresh_folder", WS, [&["f5"], &["f5"], &["cmd-shift-r", "f5"]]),
    r("app::settings", WS, [NONE, &["ctrl-,"], &["cmd-,"]]),
    r("app::quit", WS, [&["ctrl-x ctrl-c"], NONE, &["cmd-q"]]),
    r("app::toggle_sidebar", WS, [&["ctrl-c b"], &["ctrl-b"], &["cmd-b"]]),
    r("app::toggle_properties", WS, [&["ctrl-c p"], &["ctrl-i"], &["cmd-i"]]),
    r("app::toggle_stats", WS, [NONE, NONE, NONE]),
    r("app::toggle_markup", WS, [&["ctrl-c m"], &["ctrl-shift-m"], &["cmd-shift-m"]]),
    r("app::toggle_zen", WS, [&["f11", "alt-enter"], &["f11", "alt-enter"], &["ctrl-cmd-f", "alt-enter"]]),
    r("app::leave_zen", WS, [&["escape"], &["escape"], &["escape"]]),
    r("app::back", WS, [&["alt-["], &["alt-left"], &["cmd-["]]),
    r("app::forward", WS, [&["alt-]"], &["alt-right"], &["cmd-]"]]),
    r("app::next_tab", WS, [&["ctrl-tab"], &["ctrl-tab"], &["ctrl-tab"]]),
    r("app::prev_tab", WS, [&["ctrl-shift-tab"], &["ctrl-shift-tab"], &["ctrl-shift-tab"]]),
    r("app::menu_bar_open", WS, [&["f10"], &["f10"], &["f10"]]),
    r("app::menu_file", WS, [NONE, &["alt-f"], NONE]),
    r("app::menu_edit", WS, [NONE, &["alt-e"], NONE]),
    r("app::menu_view", WS, [NONE, &["alt-v"], NONE]),
    r("app::menu_go", WS, [NONE, &["alt-g"], NONE]),
    r("app::menu_help", WS, [NONE, &["alt-h"], NONE]),
    r("app::describe_bindings", WS, [&["ctrl-h b"], NONE, NONE]),
    r("app::clear_filter", FILTER, [&["escape"], &["escape"], &["escape"]]),
    // Panes (plan 10)
    r("pane::split_below", WS, [&["ctrl-x 2"], &["ctrl-k 2"], &["cmd-k 2"]]),
    r("pane::split_right", WS, [&["ctrl-x 3"], &["ctrl-\\", "ctrl-k 3"], &["cmd-\\", "cmd-k 3"]]),
    r("pane::delete", WS, [&["ctrl-x 0"], &["ctrl-k 0"], &["cmd-k 0"]]),
    r("pane::only", WS, [&["ctrl-x 1"], &["ctrl-k 1"], &["cmd-k 1"]]),
    r("pane::other", WS, [&["ctrl-x o"], &["ctrl-k o"], &["cmd-k o"]]),
    r("pane::find_file_other", WS, [&["ctrl-x 4 f", "ctrl-x 4 ctrl-f"], &["ctrl-k 4 f"], &["cmd-k 4 f"]]),
    r("pane::switch_buffer_other", WS, [&["ctrl-x 4 b"], &["ctrl-k 4 b"], &["cmd-k 4 b"]]),
    r("pane::enlarge", WS, [&["ctrl-x ^", "ctrl-x shift-6"], &["ctrl-k ^", "ctrl-k shift-6"], &["cmd-k ^", "cmd-k shift-6"]]),
    r("pane::enlarge_h", WS, [&["ctrl-x }", "ctrl-x shift-]"], &["ctrl-k }", "ctrl-k shift-]"], &["cmd-k }", "cmd-k shift-]"]]),
    r("pane::shrink_h", WS, [&["ctrl-x {", "ctrl-x shift-["], &["ctrl-k {", "ctrl-k shift-["], &["cmd-k {", "cmd-k shift-["]]),
    r("pane::balance", WS, [&["ctrl-x +", "ctrl-x shift-="], &["ctrl-k +", "ctrl-k shift-="], &["cmd-k +", "cmd-k shift-="]]),
    r("pane::outline", WS, [NONE, NONE, NONE]),
    r("pane::agenda", WS, [NONE, NONE, NONE]),
    // Capture panel and agenda tab (plan 7)
    r("capture::abort", CAPTURE_PANEL, [&["ctrl-c ctrl-k"], &["escape"], &["escape", "ctrl-c ctrl-k"]]),
    r("quick::hide", QUICK_CAPTURE, [&["escape"], &["escape"], &["escape"]]),
    r("quick::expand", QUICK_CAPTURE, [&["tab"], &["tab"], &["tab"]]),
    r("quick::template", QUICK_CAPTURE, [&["alt-t"], &["alt-t"], &["alt-t"]]),
    r("agenda::jump", AGENDA, [&["enter"], &["enter"], &["enter"]]),
    r("agenda::jump_other", AGENDA, [&["tab"], &["tab"], &["tab"]]),
    r("agenda::todo", AGENDA, [&["t"], &["t"], &["t"]]),
    r("agenda::forward", AGENDA, [&["f"], &["f"], &["f"]]),
    r("agenda::back", AGENDA, [&["b"], &["b"], &["b"]]),
    r("agenda::today", AGENDA, [&["."], &["."], &["."]]),
    r("agenda::day", AGENDA, [&["d"], &["d"], &["d"]]),
    r("agenda::week", AGENDA, [&["w"], &["w"], &["w"]]),
    r("agenda::month", AGENDA, [&["m"], &["m"], &["m"]]),
    r("agenda::refresh", AGENDA, [&["r"], &["r"], &["r"]]),
    r("agenda::filter", AGENDA, [&["/"], &["/"], &["/"]]),
    r("agenda::clear_filter", AGENDA, [&["\\"], &["\\"], &["\\"]]),
    r("agenda::next", AGENDA, [&["n"], &["n", "down"], &["n"]]),
    r("agenda::previous", AGENDA, [&["p"], &["p", "up"], &["p"]]),
    r("agenda::close", AGENDA, [&["q"], &["q"], &["q"]]),
    // Minibuffer-local
    r("mb::next", MB, [&["down", "ctrl-n"], &["down"], &["down"]]),
    r("mb::prev", MB, [&["up", "ctrl-p"], &["up"], &["up"]]),
    r("mb::page_down", MB, [&["pagedown", "ctrl-v"], &["pagedown"], &["pagedown"]]),
    r("mb::page_up", MB, [&["pageup", "alt-v"], &["pageup"], &["pageup"]]),
    r("mb::first", MB, [&["alt-<"], NONE, NONE]),
    r("mb::last", MB, [&["alt->"], NONE, NONE]),
    r("mb::insert", MB, [&["tab"], &["tab"], &["tab"]]),
    r("mb::accept", MB, [&["enter"], &["enter"], &["enter"]]),
    r("mb::accept_input", MB, [&["alt-enter"], &["alt-enter"], &["alt-enter"]]),
    r("mb::quit", MB, [&["escape", "ctrl-g"], &["escape", "ctrl-g"], &["escape", "ctrl-g"]]),
    r("mb::history_prev", MB, [&["alt-p"], &["alt-p"], &["alt-p"]]),
    r("mb::history_next", MB, [&["alt-n"], &["alt-n"], &["alt-n"]]),
    r("mb::embark_act", MB, [&["ctrl-."], &["ctrl-."], &["ctrl-."]]),
    r("mb::embark_collect", MB, [&["ctrl-,"], &["ctrl-,"], &["ctrl-,"]]),
    r("mb::backspace", MB, [&["backspace"], &["backspace"], &["backspace"]]),
    r(NO_ACTION, MB, [&["ctrl-x"], NONE, NONE]),
    // Export and its reader (plan 11)
    r("app::export_preview", WS, [&["ctrl-c ctrl-e"], &["ctrl-shift-e"], &["cmd-shift-e"]]),
    // C-g cancels the reader's replace question, as in the editor.
    r("editor::keyboard_quit", EXPORT_PREVIEW, [&["ctrl-g"], NONE, NONE]),
    r("preview::template_pick", EXPORT_PREVIEW, [&["t"], &["t"], &["t"]]),
    r("preview::export", EXPORT_PREVIEW, [&["enter"], &["enter"], &["enter"]]),
    r("preview::format_next", EXPORT_PREVIEW, [&["f"], &["f"], &["f"]]),
    r("preview::contents", EXPORT_PREVIEW, [&["c"], &["c"], &["c"]]),
    r("preview::jump_to_source", EXPORT_PREVIEW, [&["o"], &["o"], &["o"]]),
    r("preview::zoom_in", EXPORT_PREVIEW, [&["+", "=", "ctrl-=", "ctrl-+"], &["+", "=", "ctrl-=", "ctrl-+"], &["+", "=", "cmd-=", "cmd-+"]]),
    r("preview::zoom_out", EXPORT_PREVIEW, [&["-", "ctrl--"], &["-", "ctrl--"], &["-", "cmd--"]]),
    r("preview::zoom_width", EXPORT_PREVIEW, [&["w", "ctrl-0"], &["w", "ctrl-0"], &["w", "cmd-0"]]),
    r("preview::zoom_page", EXPORT_PREVIEW, [&["p"], &["p"], &["p"]]),
    r("preview::page_down", EXPORT_PREVIEW, [&["space", "pagedown"], &["space", "pagedown"], &["space", "pagedown"]]),
    r("preview::page_up", EXPORT_PREVIEW, [&["shift-space", "pageup"], &["shift-space", "pageup"], &["shift-space", "pageup"]]),
    r("preview::first_page", EXPORT_PREVIEW, [&["home"], &["home"], &["home"]]),
    r("preview::last_page", EXPORT_PREVIEW, [&["end"], &["end"], &["end"]]),
    r("preview::close", EXPORT_PREVIEW, [&["q"], &["escape"], &["escape"]]),
    // Find bar and TODO popup
    r("find::next", FIND, [&["ctrl-s"], &["enter", "f3"], &["enter", "cmd-g"]]),
    r("find::prev", FIND, [&["ctrl-r"], &["shift-enter", "shift-f3"], &["shift-enter", "cmd-shift-g"]]),
    r("find::accept", FIND, [&["enter", "escape"], &["escape"], &["escape"]]),
    r("find::cancel", FIND, [&["ctrl-g"], NONE, NONE]),
    r("todo::clear", TODO_SELECT, [&["space"], &["space"], &["space"]]),
    r("settings::page_down", SETTINGS, [&["pagedown", "ctrl-v"], &["pagedown"], &["pagedown"]]),
    r("settings::page_up", SETTINGS, [&["pageup", "alt-v"], &["pageup"], &["pageup"]]),
    r("todo::cancel", TODO_SELECT, [&["escape", "ctrl-g"], &["escape", "ctrl-g"], &["escape", "ctrl-g"]]),
    // Search overlay
    r("search::next", SO, [&["down", "ctrl-n"], &["down"], &["down"]]),
    r("search::prev", SO, [&["up", "ctrl-p"], &["up"], &["up"]]),
    r("search::open", SO, [&["enter"], &["enter"], &["enter"]]),
    r("search::close", SO, [&["escape", "ctrl-g"], &["escape", "ctrl-g"], &["escape", "ctrl-g"]]),
    r("search::next_source", SO, [&["tab"], &["tab"], &["tab"]]),
    r("search::prev_source", SO, [&["shift-tab"], &["shift-tab"], &["shift-tab"]]),
    r(NO_ACTION, SO, [&["ctrl-x"], NONE, NONE]),
];

/// The preset's whole table, in the order of the registry tables.
pub fn bindings(p: Preset) -> Vec<Binding> {
    let i = p.index();
    ROWS.iter()
        .flat_map(|row| row.keys[i].iter().map(move |k| Binding { keys: k, command: row.command, context: row.context }))
        .collect()
}

/// `bindings(Preset::Emacs)`; kept for existing callers.
pub fn default_bindings() -> Vec<Binding> {
    bindings(Preset::Emacs)
}

/// Pairs of commands bound to the same keys in the same context.
pub fn conflicts(b: &[Binding]) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for (i, x) in b.iter().enumerate() {
        for y in &b[i + 1..] {
            if x.keys == y.keys && x.context == y.context && x.command != y.command {
                out.push((x.command, y.command));
            }
        }
    }
    out
}

/// `(keys, OrgEditor command, Workspace command)` where an `OrgEditor` row would hide a `Workspace` row.
pub fn shadowed(b: &[Binding]) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = Vec::new();
    for x in b.iter().filter(|x| x.context == ED && x.command != NO_ACTION) {
        for y in b.iter().filter(|y| y.context == WS && y.command != NO_ACTION) {
            if x.keys == y.keys && x.command != y.command {
                out.push((x.keys, x.command, y.command));
            }
        }
    }
    out
}

/// `(shorter keys, longer keys)` where the longer starts with the shorter plus a space, on one dispatch path
/// (equal contexts, or one of them is `Workspace`).
pub fn prefix_clashes(b: &[Binding]) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for x in b.iter().filter(|x| x.command != NO_ACTION) {
        for y in b.iter().filter(|y| y.command != NO_ACTION) {
            let one_path = x.context == y.context || x.context == WS || y.context == WS;
            let longer = y.keys.len() > x.keys.len() + 1 && y.keys.starts_with(x.keys) && y.keys.as_bytes()[x.keys.len()] == b' ';
            if one_path && longer {
                out.push((x.keys, y.keys));
            }
        }
    }
    out
}

const MODS: [&str; 4] = ["ctrl", "alt", "shift", "cmd"];

fn is_named_key(k: &str) -> bool {
    if matches!(
        k,
        "enter" | "tab" | "escape" | "space" | "backspace" | "delete" | "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
    ) {
        return true;
    }
    k.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n)) && !k.starts_with("f0")
}

/// Splits one stroke into its modifier flags (`ctrl alt shift cmd`) and key.
fn parse_stroke(stroke: &str) -> Result<([bool; 4], &str), String> {
    let mut mods = [false; 4];
    let mut rest = stroke;
    'outer: loop {
        for (i, m) in MODS.iter().enumerate() {
            if let Some(after) = rest.strip_prefix(m).and_then(|s| s.strip_prefix('-')) {
                if after.is_empty() {
                    return Err(format!("stroke {stroke:?} has no key"));
                }
                if mods[i] {
                    return Err(format!("stroke {stroke:?} repeats {m}"));
                }
                mods[i] = true;
                rest = after;
                continue 'outer;
            }
        }
        break;
    }
    let mut chars = rest.chars();
    let single = matches!((chars.next(), chars.next()), (Some(ch), None) if ch.is_ascii_graphic());
    if single || is_named_key(rest) {
        Ok((mods, rest))
    } else {
        Err(format!("stroke {stroke:?}: bad key {rest:?}"))
    }
}

/// The system-wide quick-capture key (#423): Windows and Linux.
pub const QUICK_CAPTURE_KEY: &str = "ctrl-alt-space";
/// The system-wide quick-capture key on macOS.
pub const QUICK_CAPTURE_KEY_MACOS: &str = "cmd-shift-space";

/// The default of the `quick_capture_key` setting on this OS.
pub fn default_quick_capture_key() -> &'static str {
    if cfg!(target_os = "macos") {
        QUICK_CAPTURE_KEY_MACOS
    } else {
        QUICK_CAPTURE_KEY
    }
}

/// A system-wide key: one stroke with at least one modifier (a bare key would steal typing from every app).
pub fn check_global_key(key: &str) -> Result<(), String> {
    if key.contains(' ') {
        return Err("a global key is one stroke".into());
    }
    let (mods, _) = parse_stroke(key)?;
    if !mods.iter().any(|m| *m) {
        return Err("a global key needs a modifier".into());
    }
    Ok(())
}

/// Strokes separated by one space, each `[ctrl-][alt-][shift-][cmd-]key`.
pub fn check_keys(keys: &str) -> Result<(), String> {
    if keys.is_empty() {
        return Err("empty keys".into());
    }
    keys.split(' ').try_for_each(|s| parse_stroke(s).map(|_| ()))
}

fn format_stroke(p: Preset, mods: [bool; 4], key: &str) -> String {
    let [ctrl, alt, shift, cmd] = mods;
    let mut out = String::new();
    match p {
        Preset::Emacs => {
            for (on, s) in [(ctrl, "C-"), (alt, "M-"), (shift, "S-"), (cmd, "s-")] {
                if on {
                    out.push_str(s);
                }
            }
            out.push_str(&match key {
                "enter" => "RET".to_string(),
                "tab" => "TAB".to_string(),
                "escape" => "ESC".to_string(),
                "space" => "SPC".to_string(),
                "backspace" => "DEL".to_string(),
                "pageup" => "<prior>".to_string(),
                "pagedown" => "<next>".to_string(),
                k if is_named_key(k) => format!("<{k}>"),
                k => k.to_string(),
            });
        }
        Preset::Windows => {
            for (on, s) in [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+"), (cmd, "Win+")] {
                if on {
                    out.push_str(s);
                }
            }
            out.push_str(&named_label(key, false));
        }
        Preset::MacOs => {
            for (on, s) in [(ctrl, "\u{2303}"), (alt, "\u{2325}"), (shift, "\u{21e7}"), (cmd, "\u{2318}")] {
                if on {
                    out.push_str(s);
                }
            }
            out.push_str(&named_label(key, true));
        }
    }
    out
}

fn named_label(key: &str, mac: bool) -> String {
    let pick = |win: &str, m: &str| (if mac { m } else { win }).to_string();
    match key {
        "enter" => pick("Enter", "\u{21a9}"),
        "tab" => pick("Tab", "\u{21e5}"),
        "escape" => pick("Esc", "\u{238b}"),
        "space" => "Space".into(),
        "backspace" => pick("Backspace", "\u{232b}"),
        "delete" => pick("Delete", "\u{2326}"),
        "left" => pick("Left", "\u{2190}"),
        "right" => pick("Right", "\u{2192}"),
        "up" => pick("Up", "\u{2191}"),
        "down" => pick("Down", "\u{2193}"),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PgUp".into(),
        "pagedown" => "PgDn".into(),
        k if is_named_key(k) => k.to_uppercase(),
        k => k.to_uppercase(),
    }
}

/// The key string as the preset's users write it; strokes joined by one space. Unparsable strokes pass through.
pub fn format_keys(p: Preset, keys: &str) -> String {
    keys.split(' ')
        .map(|s| match parse_stroke(s) {
            Ok((mods, key)) => format_stroke(p, mods, key),
            Err(_) => s.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `format_keys` of the command's first row in `bindings(p)`.
pub fn key_label(p: Preset, id: &str) -> Option<String> {
    if id == NO_ACTION {
        return None;
    }
    bindings(p).into_iter().find(|b| b.command == id).map(|b| format_keys(p, b.keys))
}

/// Escape-as-Meta (Emacs only): the command of the first `Workspace` or `OrgEditor` row whose keys are `"alt-" + key`.
pub fn meta_command(p: Preset, key: &str) -> Option<&'static str> {
    if p != Preset::Emacs {
        return None;
    }
    let want = format!("alt-{key}");
    bindings(p).into_iter().find(|b| (b.context == WS || b.context == ED) && b.command != NO_ACTION && b.keys == want).map(|b| b.command)
}

/// One line of the which-key panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    pub key: String,
    pub label: String,
    pub prefix: bool,
}

/// The strokes that can follow the first `pending` strokes of each candidate `(full keys, command id)`: one entry
/// per next stroke, shown as the preset writes it, labelled with the command's M-x name, or `... +prefix` when more
/// strokes follow it. Sorted by key; `NO_ACTION` and unknown ids are skipped; labels are cut to 40 characters.
pub fn hints(p: Preset, pending: usize, candidates: &[(&str, &str)]) -> Vec<Hint> {
    let mut out: Vec<Hint> = Vec::new();
    for (keys, id) in candidates {
        if *id == NO_ACTION {
            continue;
        }
        let Some(cmd) = command(id) else { continue };
        let strokes: Vec<&str> = keys.split(' ').collect();
        let Some(stroke) = strokes.get(pending) else { continue };
        let key = format_keys(p, stroke);
        let more = strokes.len() > pending + 1;
        match out.iter_mut().find(|h| h.key == key) {
            Some(h) => {
                if more && !h.prefix {
                    h.prefix = true;
                    h.label = "... +prefix".to_string();
                }
            }
            None => {
                let label = if more { "... +prefix".to_string() } else { cut_label(cmd.name) };
                out.push(Hint { key, label, prefix: more });
            }
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

fn cut_label(s: &str) -> String {
    if s.chars().count() <= 40 {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(39).collect();
        t.push('\u{2026}');
        t
    }
}
