//! The bar above the editor for a file whose disk version needs a decision (plan 4, Task 15b): keep mine,
//! take theirs, show both; a deleted file offers keep mine or close tab.
use crate::dock::{TabContent, TabPanel};
use crate::saving::{Pause, Why};
use crate::{theme::Palette, view_memory, workspace::Workspace};
use gpui_kit::component::dock::{panel_handle, DockPlacement, InsertTarget, PanelId};
use gpui_kit::*;
use org_store::{Expect, OnDisk};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAction {
    pub label: &'static str,
    /// A registry command id, run through `Workspace::run_command`.
    pub command: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBar {
    pub text: String,
    pub actions: Vec<FileAction>,
}

fn act(label: &'static str, command: &'static str) -> FileAction {
    FileAction { label, command }
}

/// The bar for a pause on the file called `name`, if the pause has one.
pub fn file_bar(name: &str, pause: &Pause) -> Option<FileBar> {
    match pause {
        Pause::Conflict(OnDisk::Changed(_)) => Some(FileBar {
            text: format!("{name} changed on disk since you opened it, and you have unsaved changes"),
            actions: vec![act("Keep mine", "app::keep_mine"), act("Take theirs", "app::take_theirs"), act("Show both", "app::show_both")],
        }),
        Pause::Conflict(OnDisk::Missing) => Some(FileBar {
            text: format!("{name} was deleted on disk"),
            actions: vec![act("Keep mine", "app::keep_mine"), act("Close tab", "app::close_file")],
        }),
        _ => None,
    }
}

/// The bar's look: its text, then room for the buttons.
pub(crate) fn frame(text: impl IntoElement, p: Palette) -> Div {
    div()
        .px_3()
        .py_1()
        .flex()
        .items_center()
        .gap_3()
        .font_family(p.ui_font)
        .bg(p.org.priority.bg)
        .text_color(p.org.priority.fg)
        .child(div().flex_1().min_w_0().child(text))
}

pub(crate) fn button(p: Palette) -> Div {
    div().px_2().flex_none().rounded(px(4.)).border_1().border_color(p.org.priority.fg)
}

/// A live button: the pointer and a wash under it. The fading ghost's buttons have neither.
pub(crate) fn live_button(p: Palette) -> Div {
    let wash = p.org.priority.fg.opacity(0.15);
    button(p).cursor_pointer().hover(move |s| s.bg(wash))
}

/// A dismissed bar as it fades: its labels only, with nothing to click.
pub(crate) fn ghost_el(text: SharedString, labels: Vec<SharedString>, p: Palette) -> Div {
    frame(text, p).children(labels.into_iter().map(|l| button(p).child(l)))
}

/// Draws the bar; its buttons run their commands through `run_command`.
pub fn bar_el(b: FileBar, p: Palette, cx: &mut Context<Workspace>) -> Div {
    let mut row = frame(b.text, p).debug_selector(|| "file-bar".to_string());
    for a in b.actions {
        let cmd = a.command;
        row = row.child(
            live_button(p)
                .id(SharedString::from(format!("file-bar-{cmd}")))
                .debug_selector(move || format!("file-bar-{cmd}"))
                .child(a.label)
                .on_click(cx.listener(move |w, _, window, cx| {
                    w.run_command(cmd, window, cx).ok();
                })),
        );
    }
    row
}

impl Workspace {
    /// The bar of the active tab's file.
    pub fn file_bar(&self, cx: &App) -> Option<FileBar> {
        let path = self.active_path(cx)?;
        let st = self.file_state(&path)?;
        let pause = st.pause.as_ref()?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if *pause == Pause::Locked {
            let by = st.lock.as_ref().and_then(|l| l.owner.clone()).map_or("another program".to_string(), |o| o);
            return Some(FileBar {
                text: format!("{name} is locked by {by}; it may be open in Emacs"),
                actions: vec![act("Save anyway", "app::save_anyway")],
            });
        }
        file_bar(&name, pause)
    }

    /// The active file when it has a conflict pause and no save in flight.
    fn conflicted_active(&self, cx: &App) -> Option<(PathBuf, OnDisk)> {
        let path = self.active_path(cx)?;
        let st = self.file_state(&path)?;
        if st.saving {
            return None;
        }
        match &st.pause {
            Some(Pause::Conflict(x)) => Some((path, x.clone())),
            _ => None,
        }
    }

    /// `app::keep_mine`: adopt the version the bar was raised for, then write the buffer (even a clean one).
    /// The save still runs the full check, so a later change conflicts again.
    pub fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some((path, x)) = self.conflicted_active(cx) else { return };
        if let Some(st) = self.file_state_mut(&path) {
            st.expect = match x {
                OnDisk::Changed(l) => Expect::File(l.disk),
                _ => Expect::Absent,
            };
            st.pause = None;
        }
        self.save_file(&path, Why::KeepMine, cx).detach();
    }

    /// `app::take_theirs`: re-read the file and reload the tab (nothing to take when the file is gone).
    pub fn take_theirs(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, OnDisk::Changed(_))) = self.conflicted_active(cx) else { return };
        let Some(buffer) = self.buffer_of(&path, cx).map(|b| b.downgrade()) else { return };
        let target = path.clone();
        let defaults = self.defaults();
        let job = cx.background_spawn(async move {
            let l = org_store::load(&target)?;
            let doc = org_core::Document::parse(l.text.clone(), &defaults);
            Ok::<_, std::io::Error>((l, doc))
        });
        cx.spawn(async move |this, cx| {
            let r = job.await;
            this.update(cx, |w, cx| {
                // The file was closed while it was read: what is open now was not asked about.
                if w.view_of_buffer(&path, &buffer, cx).is_none() {
                    return;
                }
                match r {
                    Ok((l, doc)) => w.reload_buffer(&path, l, doc, cx),
                    Err(_) => {
                        if let Some(st) = w.file_state_mut(&path) {
                            st.pause = Some(Pause::Conflict(OnDisk::Missing));
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// `app::close_file`, the deleted bar's "Close tab": closes every view of the active file when it is gone from
    /// disk. The other views go without a question; the last goes through `close_checked`, so a dirty buffer is
    /// saved or asked about as ever.
    pub fn close_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, OnDisk::Missing)) = self.conflicted_active(cx) else { return };
        let Some(kept) = self.focused_panel(cx) else { return };
        // A prompt is already up: `close_checked` would do nothing with the last view.
        if self.quitting {
            return;
        }
        for other in self.views_of(&path, cx) {
            if other != kept {
                self.close_panel(other, window, cx);
            }
        }
        self.reveal_panel(&kept, window, cx);
        self.close_checked(kept, window, cx);
    }

    /// `app::show_both`: the disk text in a new read-only editor, split to the right; the bar stays.
    pub fn show_both(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, OnDisk::Changed(_))) = self.conflicted_active(cx) else { return };
        let target = path.clone();
        let defaults = self.defaults();
        let job = cx.background_spawn(async move {
            let l = org_store::load(&target).ok()?;
            let doc = org_core::Document::parse(l.text, &defaults);
            Some(doc)
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(doc) = job.await else { return };
            this.update_in(cx, |w, window, cx| w.open_disk_copy(&path, doc, window, cx)).ok();
        })
        .detach();
    }

    fn open_disk_copy(&mut self, path: &Path, doc: org_core::Document, window: &mut Window, cx: &mut Context<Self>) {
        let Some(orig) = self.find_tab(path, cx) else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        let initial = view_memory::initial_for(&self.memory, &self.root, rel, &doc.text, &doc.settings, self.settings.default_fold.clone());
        let th = crate::theme::editor_theme(&self.palette.get(), px(self.settings.text_size), &self.settings.todo_faces);
        let opts = self.display_options();
        let measure = self.settings.measure_px;
        let caret = (self.settings.cursor_style, self.settings.cursor_blink, self.settings.cursor_smooth);
        let marks = crate::item_style::heading_marks(self.palette.clone());
        let ed = cx.new(|cx| {
            let mut e = en_editor::OrgEditor::new(doc, None, initial, th, cx);
            e.set_heading_marks(marks, cx);
            e.set_read_only(true, cx);
            e.set_display(opts, cx);
            e.set_measure(measure, cx);
            e.set_caret_style(caret.0, cx);
            e.set_caret_blink(caret.1, cx);
            e.set_caret_smooth(caret.2, cx);
            e
        });
        let ws = cx.weak_entity();
        let panel = cx.new(|cx| {
            let mut t = TabPanel::new(TabContent::Editor(ed), None, ws, window, cx);
            t.title_override = Some(format!("{name} (on disk)").into());
            t
        });
        let node = self.group_node_of(&orig, cx);
        let id = PanelId::from(panel.entity_id());
        let handle = panel_handle(panel.clone());
        self.tab_motion.opened(id, panel.read(cx).label(cx), cx);
        self.dock.update(cx, |d, cx| {
            d.add_panel_view(handle, DockPlacement::Center, None, window, cx);
            if let Some(node) = node {
                d.move_panel(id, InsertTarget::Split { node, placement: crate::dock::SPLIT_RIGHT, size: None }, window, cx);
            }
        });
        self.panels.push(panel);
        self.reveal_panel(&orig, window, cx);
    }
}
