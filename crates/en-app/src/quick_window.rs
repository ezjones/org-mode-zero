//! Quick capture (#423, part B): the global key and the small window over `quick_capture.rs`'s model.
//!
//! The OS key is registered through a `HotkeyBackend` (the `global-hotkey` crate in the app, a fake in tests).
//! Its listener thread only posts an event over a channel; everything else runs on the GPUI main thread. The press
//! opens or hides one separate always-on-top window; the main window is never raised, restored or focused by
//! it (`quick_main_raised` counts the only place that does: the toast's Open). Filing is `quick_capture_file`.
use crate::commands::quick;
use crate::capture::{target_label, CapturePhase};
use crate::capture_file::FileOutcome;
use crate::motion::tokens::QUICK_TOAST;
use crate::quick_capture::{hotkey_to_register, FieldKind, Mode, QuickCapture, QuickEnv};
use crate::workspace::{JumpTo, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

const WIDTH: f32 = 680.0;
const LINE_H: f32 = 84.0;
const FULL_H: f32 = 520.0;

/// Registers one system-wide key. Not `Send`: it lives on the main thread.
pub trait HotkeyBackend {
    fn register(&mut self, key: &str) -> Result<(), String>;
    fn unregister(&mut self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickToast {
    pub rel: PathBuf,
    pub full: PathBuf,
    /// The file is open in a tab, so one undo step in its buffer takes the entry out again.
    pub undoable: bool,
    /// Where the new entry starts (the capture's own caret, not its parent heading).
    pub at: Option<usize>,
    /// An open file: the buffer's version right after the capture; Undo refuses when it differs.
    pub version: Option<u64>,
    /// A closed file: what Undo reverts through the door.
    pub door: Option<DoorUndo>,
}

/// A closed-file capture: the text before it and the disk state right after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorUndo {
    pub full: PathBuf,
    pub before: String,
    pub after: org_store::Disk,
}

#[derive(Default)]
pub struct QuickState {
    backend: Option<Box<dyn HotkeyBackend>>,
    wayland: bool,
    registered: Option<String>,
    refused: Option<String>,
    form: Option<QuickCapture>,
    window: Option<AnyWindowHandle>,
    opening: bool,
    toast: Option<QuickToast>,
    toast_window: Option<AnyWindowHandle>,
    toast_serial: u64,
    place: Option<String>,
    error: Option<String>,
    main_raised: u32,
    entry: Option<(PathBuf, usize)>,
    door_undo: Option<DoorUndo>,
    /// The target picker: the newest search's serial, and its hits (label, destination).
    target_gen: u64,
    target_hits: Vec<(String, crate::outline_move::DestRef)>,
    /// The main window, set when it is built.
    pub(crate) main: Option<AnyWindowHandle>,
}

/// True when the session has no X11-style global keys: Wayland (`WAYLAND_DISPLAY` set and non-empty).
pub fn wayland_session() -> bool {
    std::env::var("WAYLAND_DISPLAY").is_ok_and(|v| !v.is_empty())
}

/// The en-ext key string (`ctrl-alt-space`) as the `global-hotkey` crate spells it.
pub fn os_hotkey(key: &str) -> Result<global_hotkey::hotkey::HotKey, String> {
    let s = key.split('-').map(|p| if p == "cmd" { "super" } else { p }).collect::<Vec<_>>().join("+");
    s.parse().map_err(|e| format!("{e}"))
}

struct OsBackend {
    mgr: global_hotkey::GlobalHotKeyManager,
    key: Option<global_hotkey::hotkey::HotKey>,
}

impl HotkeyBackend for OsBackend {
    fn register(&mut self, key: &str) -> Result<(), String> {
        let hk = os_hotkey(key)?;
        self.mgr.register(hk).map_err(|e| e.to_string())?;
        self.key = Some(hk);
        Ok(())
    }
    fn unregister(&mut self) {
        if let Some(k) = self.key.take() {
            let _ = self.mgr.unregister(k);
        }
    }
}

/// The app's wiring: the OS backend, and the one listener thread that only posts a unit event to a channel the
/// main thread awaits. Does nothing (echoes once) when the OS refuses a manager.
pub fn install_os(ws: &Entity<Workspace>, cx: &mut App) {
    let wayland = wayland_session();
    let backend: Box<dyn HotkeyBackend> = if wayland {
        Box::new(Unavailable)
    } else {
        match global_hotkey::GlobalHotKeyManager::new() {
            Ok(mgr) => Box::new(OsBackend { mgr, key: None }),
            Err(e) => {
                ws.update(cx, |w, cx| w.message(format!("Quick capture key unavailable: {e}; C-c c still captures"), cx));
                return;
            }
        }
    };
    if !wayland {
        let (tx, rx) = async_channel::unbounded::<()>();
        std::thread::spawn(move || {
            let events = global_hotkey::GlobalHotKeyEvent::receiver();
            while let Ok(ev) = events.recv() {
                if ev.state == global_hotkey::HotKeyState::Pressed && tx.send_blocking(()).is_err() {
                    break;
                }
            }
        });
        let weak = ws.downgrade();
        cx.spawn(async move |cx| {
            while rx.recv().await.is_ok() {
                if weak.update(cx, |w, cx| w.quick_hotkey_pressed(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }
    ws.update(cx, |w, cx| w.quick_install(backend, wayland, cx));
}

/// Wayland has no global keys: never registers.
struct Unavailable;
impl HotkeyBackend for Unavailable {
    fn register(&mut self, _: &str) -> Result<(), String> {
        Err("unavailable".into())
    }
    fn unregister(&mut self) {}
}

impl Workspace {
    /// Installs the key backend and registers the setting's key (an empty key registers nothing).
    pub fn quick_install(&mut self, backend: Box<dyn HotkeyBackend>, wayland: bool, cx: &mut Context<Self>) {
        self.quick.backend = Some(backend);
        self.quick.wayland = wayland;
        self.quick.registered = None;
        self.quick.refused = None;
        self.quick_rebind(cx);
    }

    /// (Re-)registers the key the setting names; a refusal is echoed once per key.
    pub fn quick_rebind(&mut self, cx: &mut Context<Self>) {
        let want = hotkey_to_register(&self.settings);
        if want == self.quick.registered && (want.is_some() || self.quick.refused.is_none()) {
            return;
        }
        let q = &mut self.quick;
        if let Some(b) = q.backend.as_mut() {
            if q.registered.take().is_some() {
                b.unregister();
            }
        } else {
            return;
        }
        let Some(key) = want else {
            self.quick.refused = None;
            return;
        };
        if self.quick.wayland {
            if self.quick.refused.as_deref() != Some(&key) {
                self.quick.refused = Some(key);
                self.message("Global quick capture key unavailable on Wayland; C-c c still captures", cx);
            }
            return;
        }
        if self.quick.refused.as_deref() == Some(&key) {
            return;
        }
        match self.quick.backend.as_mut().map(|b| b.register(&key)) {
            Some(Ok(())) => {
                self.quick.registered = Some(key);
                self.quick.refused = None;
            }
            Some(Err(e)) => {
                self.quick.refused = Some(key.clone());
                self.message(format!("Quick capture key {key} refused: {e}; C-c c still captures"), cx);
            }
            None => {}
        }
    }

    /// The capture's own entry offset (from the outcome, not the event's parent heading).
    pub(crate) fn quick_note_entry(&mut self, full: &Path, at: usize) {
        self.quick.entry = Some((full.to_path_buf(), at));
    }

    /// A door write of a closed file landed: what Undo needs to revert it.
    pub(crate) fn quick_note_door(&mut self, full: &Path, before: Option<String>, after: &org_store::Disk) {
        self.quick.door_undo = before.map(|before| DoorUndo { full: full.to_path_buf(), before, after: after.clone() });
    }

    pub fn quick_window_open(&self) -> bool {
        self.quick.window.is_some()
    }
    pub fn quick_form(&self) -> Option<&QuickCapture> {
        self.quick.form.as_ref()
    }
    /// The refusal or failure the form shows.
    pub fn quick_error(&self) -> Option<&str> {
        self.quick.error.as_deref()
    }
    pub fn quick_toast(&self) -> Option<&QuickToast> {
        self.quick.toast.as_ref()
    }
    /// How many times the main window was raised by the quick-capture path (only the toast's Open does).
    pub fn quick_main_raised(&self) -> u32 {
        self.quick.main_raised
    }

    /// The listener's event, delivered on the main thread: open the window, or hide it keeping the draft.
    pub fn quick_hotkey_pressed(&mut self, cx: &mut Context<Self>) {
        if self.quick.window.is_some() || self.quick.opening {
            self.quick_hide(cx);
        } else if self.capture.offer.is_some()
            || matches!(self.capture.phase, CapturePhase::Opening | CapturePhase::Open | CapturePhase::Filing { .. } | CapturePhase::Refused(_))
            || self.draft_on_disk().is_some_and(|d| !d.quick)
        {
            self.message("A capture is already open or waiting for an answer", cx);
        } else {
            self.quick_show(cx);
        }
    }

    /// True while the quick window is open or a quick draft waits on disk: `C-c c` must not touch the slot.
    pub(crate) fn quick_holds_draft(&self) -> bool {
        self.quick.form.is_some() || self.quick.opening || self.draft_on_disk().is_some_and(|d| d.quick)
    }

    fn quick_env(&mut self, cx: &mut Context<Self>) -> QuickEnv {
        let a = self.capture_ctx(Vec::new(), cx).annotation;
        if !a.is_empty() {
            self.quick.place = Some(a);
        }
        let keywords = self.defaults().todo.iter().flat_map(|s| s.keywords.iter().map(|k| k.name.clone())).collect();
        let mut tags = std::collections::BTreeSet::new();
        if let Some(ix) = self.index() {
            for f in ix.files.values() {
                tags.extend(f.filetags.iter().chain(f.headings.iter().flat_map(|h| h.tags.iter())).filter(|t| !t.is_empty()).cloned());
            }
        }
        QuickEnv { tags: tags.into_iter().collect(), keywords, place: self.quick.place.clone() }
    }

    fn quick_show(&mut self, cx: &mut Context<Self>) {
        self.quick_drop_toast(cx);
        let env = self.quick_env(cx);
        let form = match self.quick_capture_reopen(env.clone(), cx) {
            Some(f) => f,
            None => match self.quick_capture_template(None) {
                Some(t) => QuickCapture::one_line(t, env),
                None => return self.message("No capture templates", cx),
            },
        };
        self.quick.error = None;
        self.quick.form = Some(form);
        let ws = cx.weak_entity();
        let size = size(px(WIDTH), px(LINE_H));
        let options = popup_options(size, 0.0, cx);
        self.quick.opening = true;
        // Not inside this update: the new window's first draw reads the workspace.
        cx.defer(move |cx| {
            let w2 = ws.clone();
            let r = gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| QuickView::new(ws, window, cx)));
            w2.update(cx, |w, cx| {
                w.quick.opening = false;
                match r {
                    Ok((handle, _)) if w.quick.form.is_some() => w.quick.window = Some(handle),
                    Ok((handle, _)) => {
                        // hidden before it opened
                        cx.defer(move |cx| {
                            handle.update(cx, |_, window, _| window.remove_window()).ok();
                        });
                    }
                    Err(e) => w.message(format!("Quick capture window: {e}"), cx),
                }
            })
            .ok();
        });
    }

    /// Hide: the draft is written (`capture-draft.json`) and the window closes.
    pub fn quick_hide(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.quick.form.take() {
            self.quick_capture_hide(&f, cx);
        }
        self.quick_close_window(cx);
    }

    fn quick_close_window(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.quick.window.take() {
            cx.defer(move |cx| {
                h.update(cx, |_, window, _| window.remove_window()).ok();
            });
        }
    }

    /// Sets the one line (the body) of the form.
    pub fn quick_line(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(f) = self.quick.form.as_mut() {
            f.type_line(text);
        }
        self.quick.error = None;
        cx.notify();
    }

    pub fn quick_set(&mut self, i: usize, v: &str, cx: &mut Context<Self>) {
        if let Some(f) = self.quick.form.as_mut() {
            f.set(i, v);
        }
        self.quick.error = None;
        cx.notify();
    }

    /// The Org stamp date field `i` means right now, or `None` when its text is not a date.
    pub fn quick_date_preview(&mut self, i: usize, _cx: &mut Context<Self>) -> Option<String> {
        let now = self.now();
        let f = self.quick.form.as_ref()?;
        if f.fields().get(i)?.value.trim().is_empty() {
            return None;
        }
        f.date_stamp(i, now).ok()
    }

    /// The labels of the target picker's current hits.
    pub fn quick_target_hits(&self) -> Vec<String> {
        self.quick.target_hits.iter().map(|h| h.0.clone()).collect()
    }

    /// Searches the refile destinations for `query` (case-insensitive substring): the candidates are built and
    /// filtered on `background_spawn`; an answer for a superseded search is dropped.
    pub fn quick_target_search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.quick.target_gen += 1;
        let serial = self.quick.target_gen;
        let q = query.trim().to_lowercase();
        let Some(job) = crate::refile_ui::dest_job(self, cx) else {
            self.quick.target_hits.clear();
            return;
        };
        let task = cx.background_spawn(async move {
            let mut hits = job();
            hits.retain(|h| h.0.to_lowercase().contains(&q));
            hits.truncate(8);
            hits
        });
        cx.spawn(async move |this, cx| {
            let hits = task.await;
            this.update(cx, |w, cx| {
                if w.quick.target_gen == serial {
                    w.quick.target_hits = hits;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Files into hit `i` of the picker instead of the template's target.
    pub fn quick_target_pick(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.quick.target_hits.get(i).cloned() else { return };
        if let Some(f) = self.quick.form.as_mut() {
            f.set_dest(Some(hit));
        }
        cx.notify();
    }

    /// Back to the template's own target.
    pub fn quick_target_clear(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.quick.form.as_mut() {
            f.set_dest(None);
        }
        cx.notify();
    }

    pub(crate) fn quick_expand(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.quick.form.as_mut() {
            f.tab();
        }
        cx.notify();
    }

    /// Switches the template (tab click or `C-c <key>`); the typed text of the old one is dropped.
    pub(crate) fn quick_switch(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(t) = self.quick_capture_template(Some(key)) else { return };
        let env = self.quick_env(cx);
        let mode = self.quick.form.as_ref().map(|f| f.mode()).unwrap_or(Mode::OneLine);
        let mut f = QuickCapture::one_line(t, env);
        if mode == Mode::Full {
            f.tab();
        }
        self.quick.form = Some(f);
        cx.notify();
    }

    /// Files the form; on success the window closes and the toast shows. A refusal leaves the window and says why.
    pub fn quick_submit(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.quick.form.take() else { return };
        // The filing owns the form now: a hide while it is in flight has nothing to rewrite as a draft.
        self.quick.door_undo = None;
        let task = self.quick_capture_file(&form, cx);
        cx.spawn(async move |this, cx| {
            let out = task.await;
            this.update(cx, |w, cx| match out {
                FileOutcome::Filed { rel, .. } => {
                    w.quick_close_window(cx);
                    w.quick_show_toast(rel, cx);
                }
                FileOutcome::Refused(m) | FileOutcome::Failed(m) => {
                    // Back to the form while its window is still up; hidden meanwhile, the draft on disk holds it.
                    if w.quick.window.is_some() && w.quick.form.is_none() {
                        w.quick.form = Some(form);
                    }
                    w.quick.error = Some(m.clone());
                    w.message(m, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn quick_show_toast(&mut self, rel: PathBuf, cx: &mut Context<Self>) {
        let full = if rel.is_absolute() { rel.clone() } else { self.root.join(&rel) };
        let at = self.quick.entry.take().filter(|(f, _)| *f == full).map(|(_, a)| a);
        let version = self.buffer_of(&full, cx).map(|b| b.read(cx).version());
        let door = self.quick.door_undo.take().filter(|d| d.full == full && version.is_none());
        let undoable = version.is_some() || door.is_some();
        self.quick.toast = Some(QuickToast { rel, full, undoable, at, version, door });
        self.quick.toast_serial += 1;
        let serial = self.quick.toast_serial;
        let ws = cx.weak_entity();
        let size = size(px(420.0), px(56.0));
        let options = popup_options(size, 260.0, cx);
        cx.defer(move |cx| {
            let w2 = ws.clone();
            let r = gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| ToastView { ws }));
            w2.update(cx, |w, cx| match r {
                Ok((handle, _)) if w.quick.toast_serial == serial => w.quick.toast_window = Some(handle),
                Ok((handle, _)) => {
                    cx.defer(move |cx| {
                        handle.update(cx, |_, window, _| window.remove_window()).ok();
                    });
                }
                Err(_) => {}
            })
            .ok();
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(QUICK_TOAST)).await;
            this.update(cx, |w, cx| {
                if w.quick.toast_serial == serial {
                    w.quick_drop_toast(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn quick_drop_toast(&mut self, cx: &mut Context<Self>) {
        self.quick.toast = None;
        if let Some(h) = self.quick.toast_window.take() {
            cx.defer(move |cx| {
                h.update(cx, |_, window, _| window.remove_window()).ok();
            });
        }
    }

    /// Toast Undo. An open file: one undo step, only while its buffer is still at the version the capture left.
    /// A closed file: re-read, and only when the disk still has the bytes the capture wrote, put the old text
    /// back through `org_store::save` with that disk as the basis; a change since refuses.
    pub fn quick_toast_undo(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.quick.toast.clone() else { return };
        self.quick_drop_toast(cx);
        if let (Some(v), Some(ed)) = (t.version, self.view_for(&t.full, cx)) {
            if ed.read(cx).buffer().read(cx).version() != v {
                return self.message("The file changed since the capture; not undone", cx);
            }
            ed.update(cx, |e, cx| e.undo(cx));
            return self.message("Capture undone", cx);
        }
        let Some(door) = t.door else { return self.message("Undo needs the file open", cx) };
        if self.buffer_of(&door.full, cx).is_some() {
            return self.message("The file was opened since the capture; not undone", cx);
        }
        if let Some(m) = self.door_begin(&[&door.full], cx) {
            return self.message(m, cx);
        }
        let d2 = door.clone();
        let job = cx.background_spawn(async move {
            let loaded = org_store::load(&d2.full).map_err(|e| e.to_string())?;
            if loaded.disk.hash != d2.after.hash || loaded.lossy {
                return Err("The file changed since the capture; not undone".to_string());
            }
            org_store::save(&org_store::SaveRequest { path: &d2.full, text: &d2.before, expect: &org_store::Expect::File(loaded.disk), lossy: false, ignore_lock: false })
                .map_err(|e| format!("Could not undo the capture: {e:?}"))
        });
        cx.spawn(async move |this, cx| {
            let r = job.await;
            this.update(cx, |w, cx| {
                w.door_end(&[&door.full]);
                let m = match r {
                    Ok(disk) => {
                        crate::outline_move::log_write(&door.full, crate::outline_move::Via::Door);
                        w.entry_after_write(&door.full, door.before.as_str().into(), &disk, cx);
                        "Capture undone".to_string()
                    }
                    Err(m) => m,
                };
                w.message(m, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Toast Open: the only path that raises the main window, at the entry.
    pub fn quick_toast_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.quick.toast.clone() else { return };
        self.quick.main_raised += 1;
        window.activate_window();
        match t.at {
            Some(at) => self.open_at(&t.full, JumpTo::Point(at), window, cx),
            None => self.open_at(&t.full, JumpTo::Open, window, cx),
        }
        self.quick_drop_toast(cx);
    }
}

/// `WindowKind::PopUp` is what keeps these windows out of the taskbar: gpui's Windows backend gives a popup
/// `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`; Linux and macOS popups show no taskbar entry of their own either, and
/// gpui offers no further option, so nothing more is set here.
fn popup_options(size: Size<Pixels>, below: f32, cx: &App) -> WindowOptions {
    let mut b = Bounds::centered(None, size, cx);
    b.origin.y += px(below);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(b)),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        focus: true,
        show: true,
        app_id: Some(crate::APP_ID.into()),
        ..Default::default()
    }
}

struct ToastView {
    ws: WeakEntity<Workspace>,
}

impl Render for ToastView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.ws.upgrade() else { return div().into_any_element() };
        let (p, t) = {
            let w = ws.read(cx);
            (w.palette(), w.quick_toast().cloned())
        };
        let Some(t) = t else { return div().into_any_element() };
        let (a, b) = (self.ws.clone(), self.ws.clone());
        let button = |id: &'static str, label: &'static str| framed(id.into(), label.into(), p.border, p.accent, &p).px(px(12.));
        div()
            .size_full()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .bg(p.bg_alt)
            .text_color(p.fg)
            .border_1()
            .border_color(p.border)
            .child(div().flex_1().child(format!("Captured to {}", t.rel.display())))
            .child(button("quick-open", "Open").on_click(move |_, window, cx| {
                // Open raises the main window: the main window's own handle does it.
                let main = a.clone();
                if let Some(h) = main.upgrade().and_then(|w| w.read(cx).quick.main) {
                    h.update(cx, |_, window, cx| {
                        main.update(cx, |w, cx| w.quick_toast_open(window, cx)).ok();
                    })
                    .ok();
                }
                let _ = window;
            }))
            .child(button("quick-undo", "Undo").on_click(move |_, _, cx| {
                b.update(cx, |w, cx| w.quick_toast_undo(cx)).ok();
            }))
            .into_any_element()
    }
}

/// The form: one-line start, template tabs, target, fields, the Org text fold-out.
pub struct QuickView {
    ws: WeakEntity<Workspace>,
    inputs: Vec<Option<Entity<InputState>>>,
    key: String,
    full: bool,
    preview: bool,
    focus: FocusHandle,
    target_input: Option<Entity<InputState>>,
    chord: bool,
    seen_active: bool,
    _subs: Vec<Subscription>,
}

impl QuickView {
    fn new(ws: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> QuickView {
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.seen_active = true;
            } else if this.seen_active {
                // Focus loss hides it and keeps the draft.
                this.ws.update(cx, |w, cx| w.quick_hide(cx)).ok();
            }
        });
        let mut v = QuickView { ws, inputs: Vec::new(), key: String::new(), full: false, preview: false, focus: cx.focus_handle(), target_input: None, chord: false, seen_active: false, _subs: vec![activation] };
        v.rebuild(window, cx);
        v
    }

    /// One text input per text-like field; the one-line mode shows only the body's.
    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.ws.upgrade() else { return };
        let Some(form) = ws.read(cx).quick_form().cloned() else { return };
        self.key = form.template_key().to_string();
        self.full = form.mode() == Mode::Full;
        self._subs.truncate(1);
        self.inputs.clear();
        let n = form.fields().len();
        for (i, f) in form.fields().iter().enumerate() {
            let text = matches!(f.kind, FieldKind::Text { .. } | FieldKind::Date { .. } | FieldKind::Priority | FieldKind::Body);
            if !text {
                self.inputs.push(None);
                continue;
            }
            let (value, label) = (f.value.clone(), f.label.clone());
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(label).default_value(value));
            let last = i + 1 == n;
            let ws = self.ws.clone();
            self._subs.push(cx.subscribe_in(&input, window, move |this, st, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => {
                    let v = st.read(cx).value().to_string();
                    this.ws.update(cx, |w, cx| w.quick_set(i, &v, cx)).ok();
                }
                InputEvent::PressEnter { .. } => {
                    let one = ws.upgrade().is_some_and(|w| w.read(cx).quick_form().is_some_and(|f| f.enter_files()));
                    if one || last {
                        ws.update(cx, |w, cx| w.quick_submit(cx)).ok();
                    }
                }
                _ => {}
            }));
            self.inputs.push(Some(input));
        }
        let ti = cx.new(|cx| InputState::new(window, cx).placeholder("Find a file or heading"));
        self._subs.push(cx.subscribe_in(&ti, window, |this, st, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let v = st.read(cx).value().to_string();
                this.ws.update(cx, |w, cx| w.quick_target_search(&v, cx)).ok();
            }
        }));
        self.target_input = Some(ti);
        if let Some(Some(body)) = self.inputs.last() {
            let h = body.read(cx).focus_handle(cx);
            h.focus(window, cx);
        }
    }

    /// The key after the template prefix names the template (the prefix itself is `quick::template`, a row
    /// in `en-ext`); any key ends the chord.
    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.chord {
            self.chord = false;
            let key = ev.keystroke.key.clone();
            self.ws.update(cx, |w, cx| w.quick_switch(&key, cx)).ok();
            cx.stop_propagation();
        }
    }
}

impl Render for QuickView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.ws.upgrade() else { return div().into_any_element() };
        let (form, p, tpls) = {
            let w = ws.read(cx);
            (w.quick_form().cloned(), w.palette(), w.settings().capture_templates.clone())
        };
        let Some(form) = form else { return div().into_any_element() };
        if form.template_key() != self.key || (form.mode() == Mode::Full) != self.full {
            self.rebuild(window, cx);
            window.resize(size(px(WIDTH), px(if form.mode() == Mode::Full { FULL_H } else { LINE_H })));
        }
        let full = form.mode() == Mode::Full;
        let exact = if self.preview { ws.update(cx, |w, cx| w.quick_capture_text(&form, cx)).unwrap_or_else(|e| e) } else { String::new() };
        let me = cx.entity();
        let tag = ws.read(cx).settings().preset.tag();
        let mut col = div()
            .id("quick-capture")
            .key_context(en_ext::QUICK_CAPTURE.split(" > ").next().unwrap_or_default())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev, window, cx| this.on_key(ev, window, cx)))
            .on_action(cx.listener(|this, _: &quick::Hide, _, cx| {
                this.ws.update(cx, |w, cx| w.quick_hide(cx)).ok();
            }))
            .on_action(cx.listener(|this, _: &quick::Expand, _, cx| {
                this.ws.update(cx, |w, cx| w.quick_expand(cx)).ok();
            }))
            .on_action(cx.listener(|this, _: &quick::Template, _, _| this.chord = true))
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(p.ui_font)
            .border_1()
            .border_color(p.border);
        if full {
            let mut tabs = div().flex().gap_2();
            for t in &tpls {
                let (key, on) = (t.key.clone(), t.key == form.template_key());
                let ws = self.ws.clone();
                let id = format!("quick-tab-{key}");
                tabs = tabs.child(framed(id.into(), format!("{} ({})", t.name, key), if on { p.accent } else { p.border }, p.fg, &p).toggled(on).on_click(move |_, _, cx| {
                    ws.update(cx, |w, cx| w.quick_switch(&key, cx)).ok();
                }));
            }
            let shown = form.dest_label().map(str::to_string).unwrap_or_else(|| target_label(&form.template().target));
            col = col.child(tabs).child(div().text_color(p.muted).child(format!("-> {shown}")));
            if let Some(ti) = self.target_input.clone() {
                let hits = ws.read(cx).quick_target_hits();
                let mut r = div().flex().flex_col().gap_1().child(div().flex().items_center().gap_2().child(div().w(px(90.0)).text_color(p.muted).child("Target")).child(div().flex_1().child(Input::new(&ti).bordered(true))));
                for (n, h) in hits.into_iter().enumerate() {
                    let ws = self.ws.clone();
                    r = r.child(div().id(SharedString::from(format!("quick-target-{n}"))).px_2().cursor_pointer().text_color(p.accent).child(h).on_click(move |_, _, cx| {
                        ws.update(cx, |w, cx| w.quick_target_pick(n, cx)).ok();
                    }));
                }
                col = col.child(r);
            }
        }
        for (i, f) in form.fields().iter().enumerate() {
            let one_line = !full && f.kind != FieldKind::Body;
            if one_line {
                continue;
            }
            let row = div().flex().items_center().gap_2();
            let row = match (&f.kind, self.inputs.get(i).cloned().flatten()) {
                (kind, Some(input)) => {
                    let stamp = if matches!(kind, FieldKind::Date { .. }) {
                        Some(ws.update(cx, |w, cx| w.quick_date_preview(i, cx)).map(|s| format!("= {s}")).unwrap_or_else(|| if f.value.trim().is_empty() { String::new() } else { "not a date".into() }))
                    } else {
                        None
                    };
                    row.child(div().w(px(90.0)).text_color(p.muted).child(f.label.clone())).child(div().flex_1().child(Input::new(&input).bordered(true))).children(stamp.map(|s| div().text_color(p.muted).child(s)))
                }
                (FieldKind::Tags { candidates }, None) => {
                    let mut r = row.child(div().w(px(90.0)).text_color(p.muted).child(f.label.clone()));
                    let chosen = form.tags(i);
                    for c in candidates.iter().chain(chosen.iter().filter(|t| !candidates.contains(t))) {
                        r = r.child(chip(&self.ws, i, c, chosen.contains(c), &p, true));
                    }
                    r
                }
                (FieldKind::Todo { keywords }, None) => {
                    let mut r = row.child(div().w(px(90.0)).text_color(p.muted).child(f.label.clone()));
                    for k in keywords {
                        r = r.child(chip(&self.ws, i, k, &f.value == k, &p, false));
                    }
                    r
                }
                _ => row,
            };
            col = col.child(row);
        }
        if full {
            col = col
                .child(
                    div().flex().child(
                        Button::new("quick-preview")
                            .ghost()
                            .tab_stop(false)
                            .px(px(0.))
                            .cursor_pointer()
                            .text_color(p.muted)
                            .accessibility_label("Org text")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.preview = !this.preview;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_size(rems(1.))
                                    .child(Icon::new(if self.preview { IconName::ChevronDown } else { IconName::ChevronRight }).size(px(14.)))
                                    .child("Org text"),
                            ),
                    ),
                )
                .child(div().font_family(p.ui_mono_font).child(exact))
                .child(framed("quick-file".into(), "File".into(), p.accent, p.accent, &p).px(px(12.)).on_click({
                    let ws = self.ws.clone();
                    move |_, _, cx| {
                        ws.update(cx, |w, cx| w.quick_submit(cx)).ok();
                    }
                }));
        } else {
            // The keys are the registry's rows; no key is spelled here.
            let rows = en_ext::bindings(ws.read(cx).preset());
            let hint = |id: &str| rows.iter().find(|b| b.command == id).and_then(|b| Keystroke::parse(b.keys).ok()).map(Kbd::new);
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(p.muted)
                    .text_sm()
                    .child("Enter files,")
                    .children(hint("quick::expand"))
                    .child("for the form,")
                    .children(hint("quick::hide"))
                    .child("hides"),
            );
        }
        if let Some(e) = ws.read(cx).quick_error() {
            col = col.child(div().id("quick-error").text_color(p.accent).text_sm().child(e.to_string()));
        }
        let _ = me;
        div().key_context(tag).size_full().child(col).into_any_element()
    }
}

/// The kit's outline button in the window's colours, around a label at the window's text size. Not a tab stop (Tab
/// shows the whole form), and a kit button keeps a press from moving focus, so the text input keeps it.
fn framed(id: SharedString, label: String, border: Hsla, fg: Hsla, p: &crate::theme::Palette) -> Button {
    Button::new(id)
        .outline()
        .tab_stop(false)
        .h(px(26.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(p.bg)
        .border_color(border)
        .text_color(fg)
        .cursor_pointer()
        .accessibility_label(label.clone())
        .child(div().text_size(rems(1.)).child(label))
}

fn chip(ws: &WeakEntity<Workspace>, i: usize, label: &str, on: bool, p: &crate::theme::Palette, toggle: bool) -> impl IntoElement {
    let (ws, label2) = (ws.clone(), label.to_string());
    let id = format!("quick-chip-{i}-{label}");
    framed(id.clone().into(), label.to_string(), if on { p.accent } else { p.border }, p.fg, p)
        .debug_selector(move || id)
        .toggled(on)
        .on_click(move |_, _, cx| {
            ws.update(cx, |w, cx| {
                if let Some(f) = w.quick.form.as_mut() {
                    if toggle {
                        f.toggle_tag(i, &label2);
                    } else {
                        let cur = f.fields()[i].value.clone();
                        f.set(i, if cur == label2 { "" } else { &label2 });
                    }
                }
                cx.notify();
            })
            .ok();
        })
}
