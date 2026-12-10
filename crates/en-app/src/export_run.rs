//! The export flow (plan 11, Task 9): snapshot, pick, check, confirm, build, write, echo. Everything
//! after the snapshot runs off the UI thread. A run carries a generation: a cancelled one, or one
//! whose source tab was closed before the write was issued, writes nothing.
use crate::export_assets::collect_assets;
use crate::export_job::{choose_template, remember_dir, remembered_dir, remembered_template, snapshot_of, start_dir};
use crate::file_bar::{frame, live_button};
use crate::theme::Palette;
use crate::user_templates::Templates;
use crate::workspace::Workspace;
use en_editor::{Buffer, OrgEditor};
use gpui_kit::*;
use org_core::Document;
use org_export::ir::{org_to_ir, Export};
use org_export::{build, sample_assets, suggested_name, Assets, Format, Template, FORMATS};
use org_store::{check_export_target, write_export, Disk, ExportWrite, ExportWriteError, Replace};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The save dialog, as a seam: tests answer with a fixed path.
pub trait PathPicker {
    /// `Ok(None)`: the user cancelled. `Err`: the dialog failed.
    fn pick(&self, start_dir: &Path, suggested_name: &str, cx: &mut App) -> Task<Result<Option<PathBuf>, String>>;
}

/// The native save dialog.
struct Dialog;

impl PathPicker for Dialog {
    fn pick(&self, start_dir: &Path, suggested_name: &str, cx: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        let rx = cx.prompt_for_new_path(start_dir, Some(suggested_name));
        cx.spawn(async move |_| match rx.await {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(_) => Ok(None),
        })
    }
}

/// Where the workspace's one export stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ExportRun {
    #[default]
    Idle,
    Building,
    Picking,
    /// The target exists; `disk` is what the user is asked about.
    Confirm { path: PathBuf, disk: Disk },
    Writing,
    Done(Result<PathBuf, String>),
}

/// What a run builds from, fixed at the snapshot.
struct Job {
    source: PathBuf,
    export: Export,
    template: Arc<Template>,
    format: Format,
    /// The source is a sample: its images are the bundled ones, and nothing is remembered for it.
    sample: Option<String>,
}

pub(crate) struct ExportFlow {
    run: ExportRun,
    /// Bumped by every start and cancel; a task of an older run does nothing.
    serial: u64,
    /// The buffer the run was started from: its tab carries the bar.
    buffer: Option<WeakEntity<Buffer>>,
    job: Option<Arc<Job>>,
    /// The door call is in flight: it can no longer be cancelled.
    committed: bool,
    picker: Rc<dyn PathPicker>,
}

impl Default for ExportFlow {
    fn default() -> Self {
        ExportFlow { run: ExportRun::Idle, serial: 0, buffer: None, job: None, committed: false, picker: Rc::new(Dialog) }
    }
}

impl ExportFlow {
    fn running(&self) -> bool {
        !matches!(self.run, ExportRun::Idle | ExportRun::Done(_))
    }

    /// Ends the run in `state`; its tasks are stale from here.
    fn end(&mut self, state: ExportRun) {
        self.serial += 1;
        (self.run, self.buffer, self.job, self.committed) = (state, None, None, false);
    }
}

impl Workspace {
    /// Replaces the save dialog (headless tests inject a path).
    pub fn set_export_picker(&mut self, picker: Rc<dyn PathPicker>) {
        self.export.picker = picker;
    }

    pub(crate) fn export_picker(&self) -> Rc<dyn PathPicker> {
        self.export.picker.clone()
    }

    pub fn export_run(&self) -> &ExportRun {
        &self.export.run
    }

    /// The replace question, while one is open.
    pub fn export_bar(&self) -> Option<String> {
        let ExportRun::Confirm { path, .. } = &self.export.run else { return None };
        Some(format!("{} exists. Replace it?", name_of(path)))
    }

    /// Where the keys of the active tab go when it shows the file being exported: a view of it, or
    /// its reader.
    fn export_source_focus(&self, cx: &App) -> Option<FocusHandle> {
        let source = self.export.buffer.as_ref()?;
        if let Some(reader) = self.reader(cx) {
            let reader = reader.read(cx);
            return (reader.buffer() == source).then(|| reader.focus.clone());
        }
        let ed = self.editor()?.read(cx);
        (*source == ed.buffer().downgrade()).then(|| ed.focus_handle().clone())
    }

    /// A run whose source has no tab left ends, unless its write is already issued: its bar could
    /// not be reached, and nothing is written for a closed file.
    pub(crate) fn drop_orphan_export(&mut self, cx: &mut Context<Self>) {
        if !self.export.running() || self.export.committed || self.panes_hold {
            return;
        }
        let open = self.live_panels(cx).iter().any(|p| {
            let ed = p.read(cx).editor();
            ed.is_some_and(|e| self.export.buffer.as_ref().is_some_and(|b| *b == e.read(cx).buffer().downgrade()))
        });
        if !open {
            self.export.end(ExportRun::Idle);
            self.message("Export cancelled: its tab was closed", cx);
        }
    }

    /// C-g in the source's editor or reader cancels the question its bar asks.
    pub(crate) fn export_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.export_source_focus(cx).is_some_and(|f| f.contains_focused(window, cx));
        if focused && self.export_bar().is_some() {
            cancel(self, window, cx);
        }
    }

    /// The bar, in the source's tab or its reader only.
    pub(crate) fn export_bar_el(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let text = self.export_bar().filter(|_| self.export_source_focus(cx).is_some())?;
        let act = |id: &'static str, label: &'static str, f: fn(&mut Workspace, &mut Window, &mut Context<Workspace>), cx: &mut Context<Self>| {
            live_button(p)
                .id(id)
                .debug_selector(move || id.to_string())
                .child(label)
                .on_click(cx.listener(move |w, _, window, cx| f(w, window, cx)))
        };
        let (yes, no) = (act("export-bar-replace", "Replace", replace, cx), act("export-bar-cancel", "Cancel", cancel, cx));
        Some(frame(text, p).debug_selector(|| "export-bar".to_string()).child(yes).child(no))
    }
}

/// Starts an export of the active tab (of its subtree when narrowed) to `format`.
pub fn export(ws: &mut Workspace, format: Format, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(ed) = ws.editor().cloned() else { return ws.message("No file to export", cx) };
    start(ws, &ed, None, format, window, cx);
}

/// The one flow: `source`'s text and narrowing as they are now, in `template` (`None`: the one chosen
/// for the file), to `format`.
pub(crate) fn start(
    ws: &mut Workspace,
    source: &Entity<OrgEditor>,
    template: Option<Arc<Template>>,
    format: Format,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    ws.drop_orphan_export(cx);
    if ws.export.running() {
        return ws.message("An export is running", cx);
    }
    let ed = source.read(cx);
    let path = ed.path(cx).cloned();
    let lossy = path.as_ref().and_then(|p| ws.file_state(p)).is_some_and(|s| s.lossy);
    let snapshot = snapshot_of(path.as_deref(), ed.text(cx), lossy, ed.narrowed_heading(cx), ed.version(cx), ws.root());
    let buffer = ed.buffer().downgrade();
    let sample = ws.sample_of(&buffer).map(str::to_string);
    let snapshot = match snapshot {
        Ok(s) => s,
        Err(e) => return ws.message(e, cx),
    };
    ws.export.end(ExportRun::Building);
    ws.export.buffer = Some(buffer);
    let serial = ws.export.serial;
    let defaults = ws.defaults();
    // A sample is of its own template; its stand-in source name has nothing remembered.
    let remembered = sample.clone().or_else(|| ws.app_data().and_then(|d| remembered_template(d, &snapshot.source)));
    let folder = start_dir(&snapshot.source, ws.app_data().and_then(|d| remembered_dir(d, &snapshot.source)).as_deref());
    let data_dir = ws.app_data().map(|d| d.dir.clone());
    let built = cx.background_spawn(async move {
        let doc = Document::parse(snapshot.text, &defaults);
        let export = org_to_ir(&doc, snapshot.scope, &snapshot.stem);
        let template = template.unwrap_or_else(|| {
            let templates = Templates::load(data_dir.as_deref());
            Arc::new(choose_template(&export, remembered.as_deref(), &templates.all).clone())
        });
        Job { source: snapshot.source, export, template, format, sample }
    });
    cx.spawn_in(window, async move |this, cx| {
        let job = Arc::new(built.await);
        let title = if job.export.title.is_empty() { &job.export.stem } else { &job.export.title };
        let name = suggested_name(title, job.format);
        let asked = this.update_in(cx, |w, _, cx| {
            (w.export.serial == serial).then(|| {
                w.export.run = ExportRun::Picking;
                w.export.job = Some(job.clone());
                cx.notify();
                w.export.picker.clone().pick(&folder, &name, cx)
            })
        });
        let Ok(Some(asked)) = asked else { return };
        let picked = asked.await;
        let checked = this.update_in(cx, |w, _, cx| {
            if w.export.serial != serial {
                return None;
            }
            match picked {
                Ok(Some(path)) => {
                    let (target, source) = (path.clone(), job.source.clone());
                    Some((path, cx.background_spawn(async move { check_export_target(&target, &source) })))
                }
                Ok(None) => {
                    w.export.end(ExportRun::Idle);
                    cx.notify();
                    None
                }
                Err(e) => {
                    fail(w, format!("The save dialog failed: {e}"), cx);
                    None
                }
            }
        });
        let Ok(Some((path, check))) = checked else { return };
        let found = check.await;
        this.update_in(cx, |w, window, cx| {
            if w.export.serial != serial {
                return;
            }
            match found {
                // Never written over from here: only the Replace button builds a replace.
                Ok(Some(disk)) => confirm(w, path, disk, window, cx),
                Ok(None) => write(w, path, Replace::Never, window, cx),
                Err(e) => fail(w, words(&e, &path), cx),
            }
        })
        .ok();
    })
    .detach();
}

/// The images of an export of `source`: a sample's are the bundled ones and no file is read.
pub(crate) fn assets_of(export: &Export, source: &Path, sample: Option<&str>) -> (Assets, Vec<String>) {
    match sample {
        Some(id) => (sample_assets(id), Vec::new()),
        None => collect_assets(export, source),
    }
}

/// The Replace button: the confirmed replace of the file as the bar saw it.
pub fn replace(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    ws.drop_orphan_export(cx);
    let ExportRun::Confirm { path, disk } = ws.export.run.clone() else { return };
    write(ws, path, Replace::IfUnchanged(disk), window, cx);
}

/// The Cancel button and C-g. A write already issued is not cancelled.
pub fn cancel(ws: &mut Workspace, _window: &mut Window, cx: &mut Context<Workspace>) {
    if ws.export.running() && !ws.export.committed {
        ws.export.end(ExportRun::Idle);
        cx.notify();
    }
}

/// Raises the bar, with the keys in the source's editor or reader when its tab is the active one.
fn confirm(ws: &mut Workspace, path: PathBuf, disk: Disk, window: &mut Window, cx: &mut Context<Workspace>) {
    ws.export.run = ExportRun::Confirm { path, disk };
    ws.export.committed = false;
    if let Some(focus) = ws.export_source_focus(cx).filter(|_| ws.minibuffer().is_none()) {
        focus.focus(window, cx);
    }
    cx.notify();
}

/// Loads the images and builds, then, if the run still stands, hands the bytes to the door.
fn write(ws: &mut Workspace, path: PathBuf, replace: Replace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(job) = ws.export.job.clone() else { return };
    let serial = ws.export.serial;
    ws.export.run = ExportRun::Writing;
    cx.notify();
    let input = job.clone();
    let built = cx.background_spawn(async move {
        let (assets, not_loaded) = assets_of(&input.export, &input.source, input.sample.as_deref());
        build(&input.export, input.format, &input.template, &assets).map(|bytes| (bytes, not_loaded.len()))
    });
    cx.spawn_in(window, async move |this, cx| {
        let built = built.await;
        let door = this.update_in(cx, |w, _, cx| {
            w.drop_orphan_export(cx);
            if w.export.serial != serial {
                return None;
            }
            match built {
                Ok((bytes, missing)) => {
                    w.export.committed = true;
                    let (target, source) = (path.clone(), job.source.clone());
                    let door = cx.background_spawn(async move {
                        write_export(&ExportWrite { path: &target, bytes: &bytes, source: &source, replace })
                    });
                    Some((door, missing))
                }
                Err(org_export::ExportError::Pdf(e)) => {
                    fail(w, format!("PDF failed: {e}"), cx);
                    None
                }
            }
        });
        let Ok(Some((door, missing))) = door else { return };
        let written = door.await;
        this.update_in(cx, |w, window, cx| {
            if w.export.serial != serial {
                return;
            }
            match written {
                Ok(_) => done(w, &job, path, missing, cx),
                // A file appeared since the check: ask about it, never retry.
                Err(ExportWriteError::Exists(disk)) => {
                    confirm(w, path, disk, window, cx);
                    w.drop_orphan_export(cx);
                }
                Err(e) => fail(w, words(&e, &path), cx),
            }
        })
        .ok();
    })
    .detach();
}

fn done(ws: &mut Workspace, job: &Job, path: PathBuf, missing: usize, cx: &mut Context<Workspace>) {
    let folder = path.parent().unwrap_or(Path::new("."));
    if let Some(data) = ws.app_data().filter(|_| job.sample.is_none()) {
        // Only a convenience: the export itself is on disk.
        let _ = remember_dir(data, &job.source, folder);
    }
    let format = FORMATS.iter().find(|f| f.id == job.format).map_or("", |f| f.label);
    let mut text = format!("Exported {} ({format}, {}) to {}", name_of(&path), job.template.label, folder.display());
    if missing > 0 {
        text.push_str(&format!(" \u{2014} {missing} images not found"));
    }
    ws.export.end(ExportRun::Done(Ok(path)));
    ws.message(text, cx);
}

fn fail(ws: &mut Workspace, text: String, cx: &mut Context<Workspace>) {
    ws.export.end(ExportRun::Done(Err(text.clone())));
    ws.message(text, cx);
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The door's refusal of `path`, in words.
fn words(e: &ExportWriteError, path: &Path) -> String {
    let name = name_of(path);
    match e {
        ExportWriteError::OrgTarget => "Export never writes an Org file".to_string(),
        ExportWriteError::SameAsSource => "Export never writes over the file being exported".to_string(),
        ExportWriteError::NotAFile => format!("{name} is not a regular file; nothing was written"),
        ExportWriteError::SpecialName => format!("{name} is a reserved kind of file name; nothing was written"),
        ExportWriteError::NoFolder => format!("The folder of {name} does not exist; nothing was written"),
        ExportWriteError::Protected(why) => format!("Protected, nothing was written: {why}"),
        ExportWriteError::Exists(_) => format!("{name} already exists; nothing was written"),
        ExportWriteError::Changed => format!("{name} changed since you were asked; nothing was written"),
        ExportWriteError::Io(why) => format!("Export failed: {why}"),
    }
}
