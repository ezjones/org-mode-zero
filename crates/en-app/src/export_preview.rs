//! The reader tab (plan 11, Task 10b): a live compile of a file, or of the subtree its view is narrowed
//! to, bound to the buffer. On the UI thread an edit only restarts a timer; when it fires the text is
//! copied and everything else runs in the background. One compile is in flight at most, one snapshot
//! waits behind it (the newest), and a result lands only under the newest generation. Read-only.
//! Pages are rastered off the UI thread, one task at a time, only for the pages in view and one either
//! side; an image stays until a newer one of its page lands or the cache lets it go.
//! The template gallery shows page 1 of a capped prefix in each listed template, one compile at a time,
//! in the same single compile slot as the pages.
//! The view keeps the heading it is under across compiles; the place and zoom of a file and template are
//! kept in app data, written when the tab closes, the window blurs or the app quits.
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use crate::dock::{TabContent, TabPanel};
use crate::app_data::AppData;
use crate::export_job::{choose_template, remember_template, remembered_template};
use crate::export_run::{self, assets_of};
use crate::export_preview_model::{
    anchor_at, cap_scope, place_of, source_at, visible_pages, Gen, PreviewModel, Zoom, CACHE_PAGES, PREVIEW_DEBOUNCE_MS, PREVIEW_MAX_BYTES, THUMB_PX_PER_PT, ZOOM_STEPS,
};
use crate::motion::{fx, Level, Motion};
use crate::motion::tokens::{DROP_PX, FAST};
use crate::theme::Palette;
use crate::user_templates::Templates;
use crate::workspace::Workspace;
use en_editor::{Buffer, BufferEvent, EditKind, EditorEvent, OrgEditor};
use gpui_kit::*;
use org_core::{Defaults, Document, Splice};
use org_view::lines::{classify, LineInfo, LineKind};
use org_export::ir::{org_to_ir, Scope};
use org_export::pdf::{self, Mark};
use org_export::{builtin, guess_kind, DocKind, Format, Template, FORMATS};
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How many compiles an unused Typst memo outlives.
const MEMO_MAX_AGE: usize = 10;

/// The backdrop between two pages and around the first and last.
const PAGE_GAP: f32 = 16.0;
/// How many raster requests the test seam keeps.
const REQUEST_LOG: usize = 512;
/// App data: "<source>\t<template id>" to where the reader of that pair stood.
const PLACES_FILE: &str = "reader-places.json";
/// Points of page shown above a block the view is put at.
const LEAD_PT: f32 = 4.0;
/// How far under the view's top edge a block still counts as the one at the top.
const SLACK_PT: f32 = LEAD_PT + 2.0;
/// A page whose first block starts no lower than this shows it at the top from the page's own top.
const TOP_MARGIN_PT: f32 = 96.0;
const CONTENTS_W: f32 = 220.0;
/// The most source a gallery thumbnail compiles.
const THUMB_MAX_BYTES: usize = 20_000;
/// A gallery card, and the box its page stands in.
const CARD_W: f32 = 200.0;
const CARD_PAGE_H: f32 = 260.0;
/// The alpha of the backdrop behind the gallery.
const GALLERY_SCRIM: f32 = 0.55;

/// The open template gallery.
struct Gallery {
    all: bool,
    items: Vec<Card>,
}

/// A template as the gallery lists it.
struct Card {
    id: String,
    label: String,
    /// Why a user template did not load: it has no page and cannot be picked.
    error: Option<String>,
}

/// A rastered page, and what it was rastered from.
#[derive(Clone)]
struct PageImage {
    image: Arc<RenderImage>,
    px_per_pt: f32,
    /// The compile whose document it shows.
    of: Gen,
}

/// What a page command does.
#[derive(Debug, Clone, Copy)]
pub enum PageCommand {
    ZoomIn,
    ZoomOut,
    FitWidth,
    FitPage,
    Next,
    Previous,
    First,
    Last,
}

/// Where the pages stand at one zoom in one pane, in logical pixels.
struct Layout {
    scale: f32,
    /// The height of one list item: the tallest page and the gap under it.
    item_h: f32,
    max_w: f32,
}

/// One line of the contents panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: usize,
    pub title: String,
    pub anchor: String,
}

/// A remembered place of one file and template.
struct Place {
    anchor: String,
    zoom: Zoom,
}

/// What a reader shows of its file, fixed when it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    File,
    Subtree,
}

/// What one compile starts from, copied on the UI thread.
struct Snapshot {
    r#gen: Gen,
    text: String,
    scope: Scope,
    defaults: Defaults,
}

struct Compiled {
    document: Arc<pdf::Document>,
    marks: Vec<Mark>,
    sizes: Vec<(f32, f32)>,
}

/// What a compile hands back.
struct Built {
    template: Arc<Template>,
    /// The document's kind, whatever template it is set in.
    kind: DocKind,
    /// Sections shown of all, when the scope was too long to compile whole.
    cut: Option<(usize, usize)>,
    missing_images: Vec<String>,
    compiled: Result<Compiled, String>,
}

pub struct ExportPreview {
    ws: WeakEntity<Workspace>,
    pub focus: FocusHandle,
    buffer: WeakEntity<Buffer>,
    view: WeakEntity<OrgEditor>,
    scope_kind: ScopeKind,
    source: PathBuf,
    /// The file is a sample: the template it is the sample of.
    sample: Option<String>,
    /// The heading a subtree reader is of, as of its last snapshot.
    heading: Option<String>,
    remembered: Option<String>,
    /// Chosen by the first compile that lands, then kept until another is picked.
    template: Option<Arc<Template>>,
    /// Where user templates are read from.
    data_dir: Option<PathBuf>,
    /// What there is to choose from, once first loaded; nothing compiles before.
    templates: Option<Arc<Templates>>,
    /// The load in flight; a newer one replaces it, so a stale answer never lands.
    loading: Option<Task<()>>,
    /// The document's kind, as of the last landed compile.
    kind: Option<DocKind>,
    format: Format,
    /// The small format list beside Export is open.
    format_menu: bool,
    zoom: Zoom,
    model: PreviewModel<PageImage>,
    /// The compile `doc` is of, and its page sizes in points.
    doc_gen: Gen,
    sizes: Vec<(f32, f32)>,
    scroll: UniformListScrollHandle,
    /// The pages' area as last painted, and the window's pixels per logical pixel.
    pane: Size<Pixels>,
    dpr: f32,
    /// The page the indicator names (from 0), and how far down the pages are scrolled.
    current: usize,
    top: f32,
    /// The item height and scale `top` is measured in.
    placed: Option<(f32, f32)>,
    /// Where the pages' area starts in the window.
    origin: Point<Pixels>,
    contents: Vec<Heading>,
    contents_open: bool,
    contents_scroll: UniformListScrollHandle,
    /// Remembered places by template id, until the first landing picks one.
    places: BTreeMap<String, Place>,
    /// The remembered anchor still to be shown, once there is a layout.
    restore: Option<String>,
    /// The one raster task.
    raster: Option<Task<()>>,
    /// Pages that would not raster: page, compile, scale bits.
    unrenderable: HashSet<(usize, u64, u32)>,
    requests: Vec<(usize, f32)>,
    /// The last good compile; an error leaves it here.
    doc: Option<Arc<pdf::Document>>,
    marks: Vec<Mark>,
    cut: Option<(usize, usize)>,
    missing_images: Vec<String>,
    source_closed: bool,
    /// `current_scope` when the view was last heard from.
    seen_scope: Option<Scope>,
    /// The buffer version the debounce was last restarted for.
    seen_version: u64,
    debounce: Option<Task<()>>,
    /// The compile in flight.
    compile: Option<Task<()>>,
    queued: Option<Snapshot>,
    started: u64,
    hold: bool,
    held: Option<(Gen, Built)>,
    gallery: Option<Gallery>,
    /// How often the gallery has opened: names its effects.
    gallery_opens: usize,
    /// Runs while a closed gallery's backdrop fades out; an effect no longer drawn would else replay.
    gallery_leaving: Option<Task<()>>,
    /// The one thumbnail compile; never beside `compile`.
    thumb: Option<Task<()>>,
    /// By template: the generation its thumbnail was last made under, and why it failed.
    thumbs_made: BTreeMap<String, (Gen, Option<String>)>,
    subs: Vec<Subscription>,
}

/// `app::export_preview`: the reader of the active editor's buffer and scope, opened as the next tab of
/// its pane, or focused where it already is.
pub fn open(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    open_in(ws, None, window, cx);
}

/// `open`, in `template` instead of the one chosen for the file.
pub(crate) fn open_in(ws: &mut Workspace, template: Option<Arc<Template>>, window: &mut Window, cx: &mut Context<Workspace>) {
    if ws.reader(cx).is_some() {
        return;
    }
    let (Some(ed), Some(current)) = (ws.editor().cloned(), ws.focused_panel(cx)) else {
        return ws.message("No file to export", cx);
    };
    let view = ed.read(cx);
    let path = view.path(cx).cloned();
    if path.as_ref().and_then(|p| ws.file_state(p)).is_some_and(|s| s.lossy) {
        return ws.message("Not UTF-8: export is off for this file", cx);
    }
    let buffer = view.buffer().clone();
    let scope = view.narrowed_heading(cx).map_or(Scope::File, Scope::Subtree);
    let existing = ws.live_panels(cx).into_iter().find(|p| match &p.read(cx).content {
        TabContent::Preview(r) => {
            let r = r.read(cx);
            r.buffer == buffer.downgrade() && r.current_scope(cx) == Some(scope)
        }
        _ => false,
    });
    if let Some(panel) = existing {
        return ws.reveal_panel(&panel, window, cx);
    }
    let sample = ws.sample_of(&buffer.downgrade()).map(str::to_string);
    // A sample has no file: a stand-in names its reader, and nothing is remembered under it.
    let source = path.unwrap_or_else(|| ws.root().join(format!("{}.org", sample.as_deref().unwrap_or("untitled"))));
    let data = ws.app_data().filter(|_| sample.is_none());
    let remembered = data.and_then(|d| remembered_template(d, &source));
    let places = data.map(|d| places_of(d, &source)).unwrap_or_default();
    let data_dir = ws.app_data().map(|d| d.dir.clone());
    let weak = cx.weak_entity();
    let reader = cx.new(|cx| {
        let mut reader = ExportPreview::new(weak.clone(), &ed, source, remembered, cx);
        reader.places = places;
        reader.data_dir = data_dir;
        reader.sample = sample;
        if let Some(t) = template {
            reader.format = t.default_format;
            reader.model.template = t.id.clone();
            reader.template = Some(t);
        }
        reader.load_templates(cx);
        reader
    });
    let panel = cx.new(|cx| TabPanel::new(TabContent::Preview(reader.clone()), None, weak, window, cx));
    ws.panels.push(panel.clone());
    ws.place_after(&panel, &current, window, cx);
    ws.reveal_panel(&panel, window, cx);
    // A tab made this turn does not hand the keys on to its content yet.
    let focus = reader.read(cx).focus.clone();
    focus.focus(window, cx);
}

impl Workspace {
    /// Runs `command`, which acts on the active reader, with `reader`'s tab made the active one first: its own
    /// focus report comes only after this turn.
    fn run_on_reader(&mut self, reader: &Entity<ExportPreview>, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.live_panels(cx).into_iter().find(|p| matches!(&p.read(cx).content, TabContent::Preview(r) if r == reader));
        let Some(panel) = panel else { return };
        self.panel_focused(panel.entity_id(), cx);
        self.run_command(command, window, cx).ok();
    }

    /// The reader tab of the focused file (the focused tab's own buffer), whatever its scope.
    fn preview_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        let buffer = match self.reader(cx) {
            Some(r) => r.read(cx).buffer.clone(),
            None => self.editor().filter(|_| self.focused_panel(cx).is_some())?.read(cx).buffer().downgrade(),
        };
        self.live_panels(cx).into_iter().find(|p| matches!(&p.read(cx).content, TabContent::Preview(r) if r.read(cx).buffer == buffer))
    }

    /// The top-bar Preview button: `(usable, open)`. Usable needs a file tab (or its reader) focused.
    pub fn preview_button_state(&self, cx: &App) -> (bool, bool) {
        let open = self.preview_panel(cx).is_some();
        let usable = open || (self.editor().is_some() && self.focused_panel(cx).is_some());
        (usable, open)
    }

    /// Tooltip of the top-bar Preview button: the name and the preset's key from the registry.
    pub fn preview_button_tip(&self) -> String {
        let what = "Reader / Export Preview";
        match en_ext::key_label(self.settings.preset, "app::export_preview") {
            Some(k) => format!("{what} ({k})"),
            None => what.to_string(),
        }
    }

    /// Click of the top-bar Preview button: closes the focused file's reader if open, else opens it.
    pub fn preview_button_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.preview_panel(cx) {
            return self.close_panel(panel, window, cx);
        }
        if self.preview_button_state(cx).0 {
            self.run_command("app::export_preview", window, cx).ok();
        }
    }

    /// The active tab's reader, if it is one.
    pub fn reader(&self, cx: &App) -> Option<Entity<ExportPreview>> {
        match &self.focused_panel(cx)?.read(cx).content {
            TabContent::Preview(r) => Some(r.clone()),
            _ => None,
        }
    }
}

impl ExportPreview {
    fn new(ws: WeakEntity<Workspace>, view: &Entity<OrgEditor>, source: PathBuf, remembered: Option<String>, cx: &mut Context<Self>) -> Self {
        let buffer = view.read(cx).buffer().clone();
        let scope_kind = match view.read(cx).narrowed_heading(cx) {
            Some(_) => ScopeKind::Subtree,
            None => ScopeKind::File,
        };
        let subs = vec![
            // An edit from any view of the file.
            cx.subscribe(&buffer, |this, buffer, ev: &BufferEvent, cx| match ev {
                BufferEvent::Edited { .. } => this.changed(buffer.read(cx).version(), cx),
                BufferEvent::PathChanged => {
                    if let Some(path) = buffer.read(cx).path() {
                        this.source = path.clone();
                        cx.notify();
                    }
                }
                BufferEvent::Saved => {}
            }),
            // A reload or re-parse emits no `Edited`.
            cx.observe(&buffer, |this, buffer, cx| {
                let version = buffer.read(cx).version();
                if version != this.seen_version {
                    this.changed(version, cx);
                }
            }),
            cx.observe_release(&buffer, |this, _, cx| {
                this.source_closed = true;
                this.debounce = None;
                cx.notify();
            }),
            // Narrowing and widening edit nothing.
            cx.subscribe(view, |this, _, ev: &EditorEvent, cx| {
                if *ev == EditorEvent::ViewChanged {
                    this.view_changed(cx);
                }
            }),
            cx.observe_release(view, |_, _, cx| cx.notify()),
        ];
        // Whatever path drops the tab, its images are released (`Workspace::drop_panels` does it sooner).
        cx.on_release(|this, cx| this.release(cx)).detach();
        ExportPreview {
            ws,
            focus: cx.focus_handle(),
            buffer: buffer.downgrade(),
            view: view.downgrade(),
            scope_kind,
            source,
            sample: None,
            heading: None,
            remembered,
            template: None,
            data_dir: None,
            templates: None,
            loading: None,
            kind: None,
            format: Format::Pdf,
            format_menu: false,
            zoom: Zoom::Scale(1.0),
            model: PreviewModel::new(""),
            doc_gen: Gen::default(),
            sizes: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            pane: Size::default(),
            dpr: 1.0,
            current: 0,
            top: 0.0,
            placed: None,
            origin: Point::default(),
            contents: Vec::new(),
            contents_open: false,
            contents_scroll: UniformListScrollHandle::new(),
            places: BTreeMap::new(),
            restore: None,
            raster: None,
            unrenderable: HashSet::new(),
            requests: Vec::new(),
            doc: None,
            marks: Vec::new(),
            cut: None,
            missing_images: Vec::new(),
            source_closed: false,
            seen_scope: None,
            seen_version: buffer.read(cx).version(),
            debounce: None,
            compile: None,
            queued: None,
            started: 0,
            hold: false,
            held: None,
            gallery: None,
            gallery_opens: 0,
            gallery_leaving: None,
            thumb: None,
            thumbs_made: BTreeMap::new(),
            subs,
        }
    }

    pub fn title(&self) -> SharedString {
        let stem = self.stem();
        match &self.heading {
            Some(h) => format!("Reader: {stem} \u{203a} {h}").into(),
            None => format!("Reader: {stem}").into(),
        }
    }

    fn stem(&self) -> String {
        self.source.file_stem().map_or_else(|| "untitled".to_string(), |s| s.to_string_lossy().into_owned())
    }

    /// What the view says to compile now; `None` when the view is gone or its narrowing is no longer of
    /// the reader's kind.
    pub fn current_scope(&self, cx: &App) -> Option<Scope> {
        match (self.scope_kind, self.view.upgrade()?.read(cx).narrowed_heading(cx)) {
            (ScopeKind::File, None) => Some(Scope::File),
            (ScopeKind::Subtree, Some(i)) => Some(Scope::Subtree(i)),
            _ => None,
        }
    }

    /// Why nothing can be compiled or exported now, as the header says it.
    fn notice(&self, cx: &App) -> Option<&'static str> {
        if self.source_closed {
            Some("Source closed")
        } else if self.current_scope(cx).is_none() {
            Some("Narrowing changed: reopen the reader")
        } else {
            None
        }
    }

    /// The view's rows changed: its narrowing may be on another subtree, no longer of the reader's
    /// kind, or of it again.
    fn view_changed(&mut self, cx: &mut Context<Self>) {
        let scope = self.current_scope(cx);
        if scope != self.seen_scope {
            self.seen_scope = scope;
            if scope.is_some() {
                // The pages follow what `export` would write.
                self.changed(self.seen_version, cx);
            }
            cx.notify();
        }
    }

    /// The buffer the reader is bound to.
    pub(crate) fn buffer(&self) -> &WeakEntity<Buffer> {
        &self.buffer
    }

    /// The template's next format after the chosen one, round to the first.
    fn next_format(&mut self, cx: &mut Context<Self>) {
        let Some(formats) = self.template.as_ref().map(|t| &t.formats) else { return };
        let next = formats.iter().position(|f| *f == self.format).map_or(0, |i| i + 1);
        if let Some(f) = formats.get(next % formats.len().max(1)) {
            self.format = *f;
            cx.notify();
        }
    }

    /// What there is to choose from: only the built-ins until the first load lands.
    fn templates(&self) -> Arc<Templates> {
        self.templates.clone().unwrap_or_else(|| Arc::new(Templates::builtin()))
    }

    /// Reads the user templates again, off the UI thread. The first landing starts the first compile.
    fn load_templates(&mut self, cx: &mut Context<Self>) {
        let data_dir = self.data_dir.clone();
        let loaded = cx.background_spawn(async move { Arc::new(Templates::load(data_dir.as_deref())) });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let loaded = loaded.await;
            this.update(cx, |r, cx| r.templates_landed(loaded, cx)).ok();
        }));
    }

    fn templates_landed(&mut self, loaded: Arc<Templates>, cx: &mut Context<Self>) {
        let first = self.templates.replace(loaded).is_none();
        // A user template may have changed on disk: its thumbnail is made again.
        self.thumbs_made.retain(|id, _| builtin(id).is_some());
        self.relist();
        if first {
            self.refresh(cx);
        } else {
            self.pump_thumb(cx);
        }
        cx.notify();
    }

    /// The open gallery's cards again, after the kind or the templates changed.
    fn relist(&mut self) {
        if let Some(all) = self.gallery.as_ref().map(|g| g.all) {
            let items = self.gallery_items(all);
            self.gallery = Some(Gallery { all, items });
        }
    }

    /// Sets the reader in the template `id`, remembers it for the file and compiles again. The file is
    /// not touched. False for an unknown id or a template that did not load. May be called while the
    /// workspace is being updated.
    pub fn pick_template(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(template) = self.templates().get(id).map(|t| Arc::new(t.clone())) else { return false };
        self.close_gallery(cx);
        if self.template.is_none() || !template.formats.contains(&self.format) {
            self.format = template.default_format;
        }
        self.model.template = template.id.clone();
        self.template = Some(template);
        self.places.clear();
        if self.sample.is_none() {
            let (ws, source, id) = (self.ws.clone(), self.source.clone(), id.to_string());
            // Deferred: the caller may hold the workspace.
            cx.defer(move |cx| {
                ws.update(cx, |w, cx| {
                    if let Some(Err(e)) = w.app_data().map(|d| remember_template(d, &source, &id)) {
                        w.message(format!("Template not remembered: {e}"), cx);
                    }
                })
                .ok();
            });
        }
        self.debounce = None;
        self.refresh(cx);
        cx.notify();
        true
    }

    /// The ids the gallery lists: the templates of the document's kind (built-ins first), then with
    /// `all` the others, then the user templates that did not load. A kind with no template lists them
    /// all. Empty until a compile has landed.
    pub fn gallery_ids(&self, all: bool) -> Vec<String> {
        self.gallery_items(all).into_iter().map(|c| c.id).collect()
    }

    fn gallery_items(&self, all: bool) -> Vec<Card> {
        let Some(kind) = self.kind else { return Vec::new() };
        let templates = self.templates();
        let (mut listed, rest): (Vec<&Template>, Vec<&Template>) = templates.all.iter().partition(|t| t.kind == kind);
        if all || listed.is_empty() {
            listed.extend(rest);
        }
        let yours = |label: &str| format!("{label} \u{b7} yours");
        let card = |t: &Template| {
            let label = if t.user { yours(&t.label) } else { t.label.clone() };
            Card { id: t.id.clone(), label, error: None }
        };
        let failed = templates.failed.iter().map(|(id, e)| Card { id: id.clone(), label: yours(id), error: Some(e.clone()) });
        listed.into_iter().map(card).chain(failed).collect()
    }

    fn toggle_gallery(&mut self, cx: &mut Context<Self>) {
        if self.gallery.is_some() {
            return self.close_gallery(cx);
        }
        self.gallery_opens += 1;
        self.gallery_leaving = None;
        self.gallery = Some(Gallery { all: false, items: self.gallery_items(false) });
        self.load_templates(cx);
        self.pump_thumb(cx);
        cx.notify();
    }

    /// A thumbnail compile in flight runs on and keeps the slot.
    fn close_gallery(&mut self, cx: &mut Context<Self>) {
        if self.gallery.take().is_none() {
            return;
        }
        // Off: the end state at once, and no later frame.
        self.gallery_leaving = (Motion::level(cx) != Level::Off).then(|| cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(FAST)).await;
            this.update(cx, |r, cx| {
                r.gallery_leaving = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The "All templates" toggle.
    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        let Some(all) = self.gallery.as_ref().map(|g| !g.all) else { return };
        let items = self.gallery_items(all);
        self.gallery = Some(Gallery { all, items });
        self.pump_thumb(cx);
        cx.notify();
    }

    /// Starts the first listed thumbnail not made under this generation, if the gallery is open and
    /// nothing is compiling or waiting to.
    fn pump_thumb(&mut self, cx: &mut Context<Self>) {
        let (Some(gallery), None, None, None) = (&self.gallery, &self.thumb, &self.compile, &self.queued) else { return };
        let r#gen = self.model.r#gen;
        let stale = |id: &String| self.thumbs_made.get(id).is_none_or(|made| made.0 != r#gen);
        let loaded = gallery.items.iter().filter(|c| c.error.is_none()).map(|c| &c.id);
        let Some(id) = { loaded }.find(|id| stale(id)).cloned() else { return };
        let (Some(scope), Some(buffer)) = (self.current_scope(cx), self.buffer.upgrade()) else { return };
        let buffer = buffer.read(cx);
        let snapshot = Snapshot { r#gen, text: buffer.text().to_string(), scope, defaults: buffer.defaults().clone() };
        let (source, stem, wanted, templates) = (self.source.clone(), self.stem(), id.clone(), self.templates());
        let sample = self.sample.clone();
        let made = cx.background_spawn(async move { thumbnail(snapshot, &source, &stem, templates.get(&wanted), sample.as_deref()) });
        self.thumb = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            this.update(cx, |r, cx| r.land_thumb(r#gen, id, made, cx)).ok();
        }));
    }

    fn land_thumb(&mut self, r#gen: Gen, id: String, made: Result<Arc<RenderImage>, String>, cx: &mut Context<Self>) {
        self.thumb = None;
        if r#gen == self.model.r#gen {
            let (old, error) = match made {
                Ok(image) => (self.model.land_thumb(r#gen, &id, PageImage { image, px_per_pt: THUMB_PX_PER_PT, of: r#gen }), None),
                Err(e) => (self.model.thumbs.remove(&id), Some(e)),
            };
            drop_images(old.into_iter().map(|p| p.image).collect(), cx);
            self.thumbs_made.insert(id, (r#gen, error));
        }
        match self.queued.take() {
            Some(next) => self.start(next, cx),
            None => self.pump_thumb(cx),
        }
        cx.notify();
    }

    /// The error on the card of template `id`: why it did not load, or did not compile.
    #[doc(hidden)]
    pub fn gallery_error(&self, id: &str) -> Option<String> {
        let load = self.gallery_items(true).into_iter().find(|c| c.id == id).and_then(|c| c.error);
        load.or_else(|| self.thumbs_made.get(id).and_then(|m| m.1.clone()))
    }

    #[doc(hidden)]
    pub fn missing_images(&self) -> &[String] {
        &self.missing_images
    }

    #[doc(hidden)]
    pub fn gallery_open(&self) -> bool {
        self.gallery.is_some()
    }

    /// The templates a thumbnail image is held for.
    #[doc(hidden)]
    pub fn thumbnail_ids(&self) -> Vec<String> {
        self.model.thumbs.keys().cloned().collect()
    }

    /// The buffer changed: restarts the debounce, and does nothing else.
    fn changed(&mut self, version: u64, cx: &mut Context<Self>) {
        self.seen_version = version;
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(PREVIEW_DEBOUNCE_MS)).await;
            this.update(cx, |r, cx| r.refresh(cx)).ok();
        }));
    }

    /// A new generation from the text as it is now: compiled at once, or queued behind the compile in
    /// flight in place of whatever waited there.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (Some(scope), Some(buffer), Some(view)) = (self.current_scope(cx), self.buffer.upgrade(), self.view.upgrade()) else {
            return;
        };
        // The first load starts the first compile: it may be a user template that is named.
        if self.templates.is_none() {
            return;
        }
        self.seen_scope = Some(scope);
        self.heading = view.read(cx).narrowed_title(cx);
        let buffer = buffer.read(cx);
        let snapshot = Snapshot { r#gen: self.model.bump(), text: buffer.text().to_string(), scope, defaults: buffer.defaults().clone() };
        match (&self.compile, &self.thumb) {
            (None, None) => self.start(snapshot, cx),
            _ => self.queued = Some(snapshot),
        }
        cx.notify();
    }

    fn start(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.started += 1;
        let r#gen = snapshot.r#gen;
        let (template, remembered) = (self.template.clone(), self.remembered.clone());
        let (source, stem) = (self.source.clone(), self.stem());
        let templates = self.templates();
        let sample = self.sample.clone();
        let built = cx.background_spawn(async move { build(snapshot, &source, &stem, sample.as_deref(), template, remembered.as_deref(), &templates) });
        self.compile = Some(cx.spawn(async move |this, cx| {
            let built = built.await;
            this.update(cx, |r, cx| {
                if r.hold {
                    r.held = Some((r#gen, built));
                } else {
                    r.land(r#gen, built, cx);
                }
            })
            .ok();
        }));
    }

    /// The compile in flight is over: kept if nothing newer was asked for, then the waiting one starts.
    fn land(&mut self, r#gen: Gen, built: Built, cx: &mut Context<Self>) {
        self.compile = None;
        let sizes = match &built.compiled {
            Ok(c) => Ok(c.sizes.clone()),
            Err(e) => Err(e.clone()),
        };
        if self.model.land_doc(r#gen, sizes) {
            self.kind = Some(built.kind);
            if self.template.is_none() {
                if let Some(place) = self.places.remove(&built.template.id) {
                    self.zoom = place.zoom;
                    self.restore = Some(place.anchor);
                }
                self.places.clear();
                self.format = built.template.default_format;
                self.model.template = built.template.id.clone();
                self.template = Some(built.template);
            }
            self.cut = built.cut;
            self.missing_images = built.missing_images;
            if let Ok(c) = built.compiled {
                // Read from the old pages, shown again in the new ones.
                let kept = self.kept();
                self.contents = contents_of(&c.marks);
                self.doc = Some(c.document);
                self.marks = c.marks;
                self.sizes = c.sizes;
                self.doc_gen = r#gen;
                self.unrenderable.clear();
                // The view stays where it is (a changed page size is placed at the next render).
                let last = self.sizes.len().saturating_sub(1);
                if self.current > last {
                    self.place(last);
                }
                if let Some((anchor, below)) = kept {
                    self.show_anchor(&anchor, below);
                }
                self.settle();
                self.pump(cx);
            }
        }
        // The kind may have changed under an open gallery.
        self.relist();
        match self.queued.take() {
            Some(next) => self.start(next, cx),
            None => self.pump_thumb(cx),
        }
        cx.notify();
    }

    /// The tab closed: every task and image goes, and nothing lands afterwards.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.release(cx);
        self.subs.clear();
    }

    fn release(&mut self, cx: &mut App) {
        drop_images(self.model.close().into_iter().map(|p| p.image).collect(), cx);
        (self.debounce, self.compile, self.queued, self.held) = (None, None, None, None);
        self.loading = None;
        (self.raster, self.thumb, self.gallery, self.gallery_leaving) = (None, None, None, None);
        self.thumbs_made.clear();
        (self.doc, self.marks, self.sizes) = (None, Vec::new(), Vec::new());
        self.contents.clear();
    }

    fn layout(&self) -> Option<Layout> {
        let (pane_w, pane_h) = (f32::from(self.pane.width), f32::from(self.pane.height));
        if self.sizes.is_empty() || pane_w <= 0.0 || pane_h <= 0.0 {
            return None;
        }
        let (w, h) = self.sizes.iter().fold((0.0f32, 0.0f32), |(w, h), s| (w.max(s.0), h.max(s.1)));
        let scale = self.zoom.scale(w, h, pane_w - 2.0 * PAGE_GAP, pane_h - 2.0 * PAGE_GAP).max(0.05);
        Some(Layout { scale, item_h: h * scale + PAGE_GAP, max_w: w * scale })
    }

    /// Puts `page` at the top of the view, or as near as the end of the list allows.
    fn place(&mut self, page: usize) {
        self.current = page;
        let Some(l) = self.layout() else { return };
        self.set_top(&l, l.item_h * page as f32);
    }

    /// Scrolls the pages to `top`, as far as the list goes.
    fn set_top(&mut self, l: &Layout, top: f32) {
        let end = (l.item_h * self.sizes.len() as f32 - f32::from(self.pane.height)).max(0.0);
        self.top = top.min(end).max(0.0);
        self.placed = Some((l.item_h, l.scale));
        let mut state = self.scroll.0.borrow_mut();
        state.deferred_scroll_to_item = None;
        let x = state.base_handle.offset().x;
        state.base_handle.set_offset(point(x, px(-self.top)));
    }

    /// The page and the height on it, in points, at the view's top edge.
    fn top_spot(&self) -> Option<(usize, f32)> {
        let (item_h, scale) = self.placed?;
        let page = ((self.top / item_h) as usize).min(self.sizes.len().checked_sub(1)?);
        Some((page, (self.top - item_h * page as f32 - PAGE_GAP / 2.0) / scale))
    }

    /// The point whose heading and block are "at the top": just under the edge, or the first block of a
    /// page of which only the top margin lies above it.
    fn query_spot(&self) -> Option<(usize, f32)> {
        let (page, y) = self.top_spot()?;
        let y = y + SLACK_PT;
        let first = self.marks.iter().filter(|m| m.page == page).map(|m| m.y_pt).min_by(f32::total_cmp);
        Some((page, first.filter(|&f| f > y && f <= TOP_MARGIN_PT).unwrap_or(y)))
    }

    /// Puts the point `y_pt` down `page` (negative: above it) at the view's top edge.
    fn show_spot(&mut self, page: usize, y_pt: f32) {
        let Some(l) = self.layout() else { return };
        let top = l.item_h * page as f32 + PAGE_GAP / 2.0 + y_pt * l.scale;
        self.set_top(&l, top);
        self.current = ((self.top / l.item_h) as usize).min(self.sizes.len() - 1);
    }

    /// Puts the heading `anchor`, and `below` points past it, at the view's top.
    fn show_anchor(&mut self, anchor: &str, below: f32) {
        if let Some((page, y)) = place_of(&self.marks, anchor) {
            self.show_spot(page, y + below);
        }
    }

    /// The heading the top of the view is under, and how far past it the view is, in points.
    fn kept(&self) -> Option<(String, f32)> {
        let (page, y) = self.query_spot()?;
        let anchor = anchor_at(&self.marks, page, y)?;
        let (head_page, head_y) = place_of(&self.marks, &anchor)?;
        let (item_h, scale) = self.placed?;
        let head = item_h * head_page as f32 + PAGE_GAP / 2.0 + head_y * scale;
        let below = (self.top - head) / scale;
        // At or above its own heading: the heading goes to the top.
        Some((anchor, if below < 0.0 { -LEAD_PT } else { below }))
    }

    /// Shows the remembered heading once the pages have a layout.
    fn settle(&mut self) {
        if self.layout().is_none() || self.marks.is_empty() {
            return;
        }
        if let Some(anchor) = self.restore.take() {
            self.show_anchor(&anchor, -LEAD_PT);
        }
    }

    /// Scrolls to the heading on line `i` of the contents.
    pub fn contents_jump(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(anchor) = self.contents.get(i).map(|h| h.anchor.clone()) else { return };
        self.show_anchor(&anchor, -LEAD_PT);
        self.pump(cx);
        cx.notify();
    }

    pub fn contents(&self) -> &[Heading] {
        &self.contents
    }

    /// The line of the contents the top of the view is under.
    fn current_heading(&self) -> Option<usize> {
        let (page, y) = self.query_spot()?;
        let anchor = anchor_at(&self.marks, page, y)?;
        self.contents.iter().position(|h| h.anchor == anchor)
    }

    #[doc(hidden)]
    pub fn top_heading(&self) -> Option<String> {
        self.current_heading().map(|i| self.contents[i].title.clone())
    }

    /// The page (from 0) at the view's top edge.
    #[doc(hidden)]
    pub fn top_page(&self) -> usize {
        self.top_spot().map_or(0, |s| s.0)
    }

    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Test seam: scrolls the block of source offset `src` to the top.
    #[doc(hidden)]
    pub fn show_source(&mut self, src: usize, cx: &mut Context<Self>) {
        let Some((page, y)) = self.marks.iter().rev().find(|m| m.src <= src).map(|m| (m.page, m.y_pt)) else { return };
        self.show_spot(page, y - LEAD_PT);
        self.pump(cx);
        cx.notify();
    }

    /// What `reader-places.json` should hold for this reader; `None` before it has shown its place.
    fn place_entry(&self) -> Option<(String, serde_json::Value)> {
        if self.sample.is_some() {
            return None;
        }
        let template = self.template.as_ref()?;
        if self.restore.is_some() {
            return None;
        }
        let (page, y) = self.query_spot()?;
        let anchor = anchor_at(&self.marks, page, y).unwrap_or_default();
        let zoom = match self.zoom {
            Zoom::FitWidth => "fit-width".to_string(),
            Zoom::FitPage => "fit-page".to_string(),
            Zoom::Scale(s) => s.to_string(),
        };
        let key = format!("{}\t{}", self.source.to_string_lossy(), template.id);
        Some((key, serde_json::json!({ "anchor": anchor, "zoom": zoom })))
    }

    /// A double click on `page` at window height `y`: the source of the block there.
    fn page_clicked(&mut self, page: usize, y: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some((item_h, scale)) = self.placed else { return };
        let y_pt = (f32::from(y - self.origin.y) + self.top - item_h * page as f32 - PAGE_GAP / 2.0) / scale;
        let Some(src) = source_at(&self.marks, page, y_pt).or_else(|| self.marks.first().map(|m| m.src)) else { return };
        let (ws, view) = (self.ws.clone(), self.view.clone());
        // The workspace reads the readers on its way: not while this one is being updated.
        window.defer(cx, move |window, cx| {
            ws.update(cx, |w, cx| go_to_source(w, view.upgrade(), src, window, cx)).ok();
        });
    }

    /// Focuses the reader and runs `command` on it.
    fn run(&mut self, command: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let (ws, me) = (self.ws.clone(), cx.entity());
        // The workspace reads the readers on its way: not while this one is being updated.
        window.defer(cx, move |window, cx| {
            ws.update(cx, |w, cx| w.run_on_reader(&me, command, window, cx)).ok();
        });
    }

    /// The wheel moved the list: the page is read from where it now stands.
    fn scrolled(&mut self, cx: &mut Context<Self>) {
        let Some(l) = self.layout() else { return };
        let handle = self.scroll.0.borrow().base_handle.clone();
        let top = (-f32::from(handle.offset().y)).max(0.0);
        if (top - self.top).abs() < 0.5 {
            return;
        }
        self.top = top;
        let last = self.sizes.len() - 1;
        let at_end = top + f32::from(self.pane.height) >= l.item_h * self.sizes.len() as f32 - 0.5;
        self.current = if at_end { last } else { (((top + l.item_h * 0.5) / l.item_h) as usize).min(last) };
        self.pump(cx);
        cx.notify();
    }

    fn page_command(&mut self, command: PageCommand, cx: &mut Context<Self>) {
        let last = self.sizes.len().saturating_sub(1);
        let mut page = self.current;
        match command {
            PageCommand::ZoomIn => self.zoom = self.zoom.step_in(),
            PageCommand::ZoomOut => self.zoom = self.zoom.step_out(),
            PageCommand::FitWidth => self.zoom = Zoom::FitWidth,
            PageCommand::FitPage => self.zoom = Zoom::FitPage,
            PageCommand::Next => page = (page + 1).min(last),
            PageCommand::Previous => page = page.saturating_sub(1),
            PageCommand::First => page = 0,
            PageCommand::Last => page = last,
        }
        self.place(page);
        self.pump(cx);
        cx.notify();
    }

    /// The pages' area was painted at `pane`.
    fn measured(&mut self, bounds: Bounds<Pixels>, dpr: f32, cx: &mut Context<Self>) {
        self.origin = bounds.origin;
        if (bounds.size, dpr) == (self.pane, self.dpr) {
            return;
        }
        (self.pane, self.dpr) = (bounds.size, dpr);
        self.settle();
        self.pump(cx);
        cx.notify();
    }

    /// Starts the raster of the first page in view that has no image of this document at this zoom,
    /// unless one is running.
    fn pump(&mut self, cx: &mut Context<Self>) {
        let (None, Some(doc), Some(l)) = (&self.raster, self.doc.clone(), self.layout()) else { return };
        let heights = vec![l.item_h - PAGE_GAP; self.sizes.len()];
        let px_per_pt = l.scale * self.dpr;
        let of = self.doc_gen;
        // No more than the cache holds, or the pages would push each other out for ever.
        let missing = visible_pages(self.top, f32::from(self.pane.height), &heights, PAGE_GAP).take(CACHE_PAGES).find(|&page| {
            !self.unrenderable.contains(&(page, of.0, px_per_pt.to_bits()))
                && self.model.cache.get(page).is_none_or(|i| i.of != of || i.px_per_pt != px_per_pt)
        });
        let Some(page) = missing else { return };
        if self.requests.len() >= REQUEST_LOG {
            self.requests.drain(..REQUEST_LOG / 2);
        }
        self.requests.push((page, px_per_pt));
        let r#gen = self.model.r#gen;
        let image = cx.background_spawn(async move { raster(&doc, page, px_per_pt) });
        self.raster = Some(cx.spawn(async move |this, cx| {
            let image = image.await;
            this.update(cx, |r, cx| {
                r.raster = None;
                match image {
                    // Of a document no longer shown, or under a generation since passed: asked again.
                    Some(image) if of == r.doc_gen => {
                        if let Some(out) = r.model.land_page(r#gen, page, PageImage { image, px_per_pt, of }) {
                            drop_images(out.into_iter().map(|p| p.image).collect(), cx);
                        }
                    }
                    Some(_) => {}
                    None => {
                        r.unrenderable.insert((page, of.0, px_per_pt.to_bits()));
                    }
                }
                r.pump(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// One list item: the page's image, white until it lands, centred on the backdrop.
    fn page_item(&self, page: usize, l: &Layout, cx: &Context<Self>) -> AnyElement {
        let (w, h) = self.sizes.get(page).map_or((0.0, 0.0), |s| (s.0 * l.scale, s.1 * l.scale));
        let image = self.model.cache.get(page).map(|i| {
            let el = img(i.image.clone()).w(px(w)).h(px(h));
            fx::drop_in(el, ElementId::Name(format!("reader-page-{page}-{:?}", i.image.id).into()), 0.0, cx)
        });
        div()
            .w_full()
            .min_w(px(l.max_w + 2.0 * PAGE_GAP))
            .h(px(l.item_h))
            .pt(px(PAGE_GAP / 2.0))
            .flex()
            .justify_center()
            .items_start()
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(w))
                    .h(px(h))
                    .bg(white())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |r, e: &MouseDownEvent, window, cx| {
                            if e.click_count == 2 {
                                r.page_clicked(page, e.position.y, window, cx);
                            }
                        }),
                    )
                    .children(image),
            )
            .into_any_element()
    }

    /// `p. N / M`, empty before there are pages.
    #[doc(hidden)]
    pub fn indicator(&self) -> String {
        match self.sizes.len() {
            0 => String::new(),
            n => format!("p. {} / {n}", self.current + 1),
        }
    }

    /// Test seam: the pages asked of the rasteriser, with their pixels per point.
    #[doc(hidden)]
    pub fn raster_requests(&self) -> &[(usize, f32)] {
        &self.requests
    }

    #[doc(hidden)]
    pub fn cached_pages(&self) -> usize {
        self.model.cache.len()
    }

    /// The buffer is gone: the last results stay, nothing more is compiled.
    pub fn is_source_closed(&self) -> bool {
        self.source_closed
    }

    /// A compile is running.
    pub fn is_updating(&self) -> bool {
        self.compile.is_some() || self.queued.is_some()
    }

    /// The newest generation asked for.
    pub fn generation(&self) -> Gen {
        self.model.r#gen
    }

    /// The format the Export button writes.
    pub fn format(&self) -> Format {
        self.format
    }

    /// Picks `format` from the menu and exports in it.
    fn export_as(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.format = format;
        self.format_menu = false;
        cx.notify();
        self.run("preview::export", window, cx);
    }

    pub fn template_id(&self) -> Option<&str> {
        self.template.as_ref().map(|t| t.id.as_str())
    }

    /// The last good compile.
    pub fn document(&self) -> Option<Arc<pdf::Document>> {
        self.doc.clone()
    }

    pub fn page_count(&self) -> usize {
        self.doc.as_ref().map_or(0, |d| d.page_count())
    }

    /// The landed pages' text.
    pub fn page_texts(&self) -> Vec<String> {
        self.doc.as_ref().map_or_else(Vec::new, |d| d.page_texts())
    }

    /// How many compiles have started.
    #[doc(hidden)]
    pub fn compiles_started(&self) -> u64 {
        self.started
    }

    /// Test seam: a finished compile stays in flight until `release_compile`.
    #[doc(hidden)]
    pub fn hold_compile(&mut self) {
        self.hold = true;
    }

    #[doc(hidden)]
    pub fn release_compile(&mut self, cx: &mut Context<Self>) {
        self.hold = false;
        if let Some((r#gen, built)) = self.held.take() {
            self.land(r#gen, built, cx);
        }
    }
}

/// `preview::export`: Task 9's flow from the reader's view as it is now (never capped), in the
/// reader's template and format.
pub fn export(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(reader) = ws.reader(cx) else { return ws.message("No reader to export", cx) };
    let reader = reader.read(cx);
    if let Some(why) = reader.notice(cx) {
        return ws.message(why, cx);
    }
    let (Some(view), Some(template), format) = (reader.view.upgrade(), reader.template.clone(), reader.format) else {
        return ws.message("The preview is not ready yet", cx);
    };
    export_run::start(ws, &view, Some(template), format, window, cx);
}

/// `preview::template_pick`: opens or closes the active reader's template gallery.
pub fn template_pick(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    if let Some(reader) = ws.reader(cx) {
        reader.update(cx, |r, cx| r.toggle_gallery(cx));
    }
}

/// `app::export_pin_template`: writes the template the file's reader shows (with none open, the one an
/// export would take) into its `#+EXPORT_TEMPLATE` line, through the buffer: one undo step.
pub fn pin_template(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    let active = ws.reader(cx);
    let view = match &active {
        Some(r) => r.read(cx).view.upgrade(),
        None => ws.editor().cloned(),
    };
    let Some(view) = view else { return ws.message("No file to pin a template in", cx) };
    let ed = view.read(cx);
    if ed.narrowed_heading(cx).is_some() {
        return ws.message("Widen to pin the template", cx);
    }
    let Some(path) = ed.path(cx).cloned() else { return ws.message("No file to pin a template in", cx) };
    if ed.read_only(cx) || ws.file_state(&path).is_some_and(|s| s.lossy) {
        return ws.message("Buffer is read-only", cx);
    }
    let buffer = ed.buffer().downgrade();
    // The active reader, else the buffer's reader of the whole file, else any of its readers.
    let reader = active.or_else(|| {
        let mut readers: Vec<_> = ws
            .live_panels(cx)
            .into_iter()
            .filter_map(|p| match &p.read(cx).content {
                TabContent::Preview(r) if r.read(cx).buffer == buffer => Some(r.clone()),
                _ => None,
            })
            .collect();
        readers.sort_by_key(|r| r.read(cx).scope_kind != ScopeKind::File);
        readers.into_iter().next()
    });
    let shown = reader.and_then(|r| r.read(cx).template_id().map(str::to_string));
    let remembered = ws.app_data().and_then(|d| remembered_template(d, &path));
    let (text, version) = (ed.text(cx).to_string(), ed.version(cx));
    let defaults = ed.buffer().read(cx).defaults().clone();
    let data_dir = ws.app_data().map(|d| d.dir.clone());
    // The IR build is off the UI thread, like every other.
    let built = cx.background_spawn(async move {
        let doc = Document::parse(text, &defaults);
        let export = org_to_ir(&doc, Scope::File, "");
        let id = shown.unwrap_or_else(|| {
            let templates = Templates::load(data_dir.as_deref());
            choose_template(&export, remembered.as_deref(), &templates.all).id.clone()
        });
        (pin_splice(&doc, export.template_line, &id), id)
    });
    let view = view.downgrade();
    cx.spawn(async move |ws, cx| {
        let (splice, id) = built.await;
        ws.update(cx, |ws, cx| {
            let Some(view) = view.upgrade() else { return };
            let ed = view.read(cx);
            // The splice is of the text as it was copied.
            if ed.version(cx) != version || ed.narrowed_heading(cx).is_some() {
                return ws.message("The file changed: pin the template again", cx);
            }
            // The caret stays on its text.
            let point = ed.point();
            let caret = if point >= splice.to { point + splice.insert.len() - (splice.to - splice.from) } else { point.min(splice.from) };
            if view.update(cx, |e, cx| e.apply(vec![splice], caret, EditKind::Op, cx)) {
                ws.message(format!("Pinned template {id}"), cx);
            }
        })
        .ok();
    })
    .detach();
}

/// The change that makes `id` the file's template: the value of `line`, or else a new line after the
/// keyword lines at the top (after a file property drawer, if there is one).
fn pin_splice(doc: &Document, line: Option<Range<usize>>, id: &str) -> Splice {
    if let Some(line) = line {
        let value = line.start + doc.text[line.clone()].find(':').map_or(line.len(), |at| at + 1);
        let rest = &doc.text[value..line.end];
        let trimmed = rest.trim_matches([' ', '\t']);
        if trimmed.is_empty() {
            return Splice { from: value, to: line.end, insert: format!(" {id}") };
        }
        let from = value + rest.len() - rest.trim_start_matches([' ', '\t']).len();
        return Splice { from, to: from + trimmed.len(), insert: id.to_string() };
    }
    let lines = classify(doc).lines;
    let drawer = match lines.first().map(|l| l.kind) {
        Some(LineKind::PropertiesBegin(None)) => lines.iter().position(|l| l.kind == LineKind::DrawerEnd).map_or(0, |i| i + 1),
        _ => 0,
    };
    // A caption or name belongs to what follows it: the new line goes above.
    let keyword = |l: &&LineInfo| {
        let head = doc.text[l.start..l.end].trim_start().to_ascii_uppercase();
        l.kind == LineKind::Keyword && !["#+CAPTION", "#+NAME:", "#+ATTR_", "#+HEADER", "#+PLOT:", "#+RESULTS"].iter().any(|k| head.starts_with(k))
    };
    let end = drawer + lines[drawer..].iter().take_while(keyword).count();
    let nl = doc.newline();
    let new = format!("#+EXPORT_TEMPLATE: {id}");
    match end.checked_sub(1).map(|i| lines[i]) {
        // The last line, with no newline of its own.
        Some(last) if last.next == last.end => Splice { from: last.end, to: last.end, insert: format!("{nl}{new}") },
        Some(last) => Splice { from: last.next, to: last.next, insert: format!("{new}{nl}") },
        None => {
            let at = if doc.text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
            Splice { from: at, to: at, insert: format!("{new}{nl}") }
        }
    }
}

/// `preview::format_next`.
pub fn format_next(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    if let Some(reader) = ws.reader(cx) {
        reader.update(cx, |r, cx| r.next_format(cx));
    }
}

/// The zoom and paging commands of the active reader.
pub fn page_command(ws: &mut Workspace, command: PageCommand, cx: &mut Context<Workspace>) {
    if let Some(reader) = ws.reader(cx) {
        reader.update(cx, |r, cx| r.page_command(command, cx));
    }
}

/// `preview::contents`: shows or hides the contents panel.
pub fn toggle_contents(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    if let Some(reader) = ws.reader(cx) {
        reader.update(cx, |r, cx| {
            r.contents_open = !r.contents_open;
            cx.notify();
        });
    }
}

/// `preview::jump_to_source`: the source of the block at the top of the active reader.
pub fn jump_to_source(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(reader) = ws.reader(cx) else { return ws.message("No reader", cx) };
    let reader = reader.read(cx);
    let Some(src) = reader.query_spot().and_then(|(page, y)| source_at(&reader.marks, page, y).or_else(|| reader.marks.first().map(|m| m.src))) else {
        return ws.message("The preview is not ready yet", cx);
    };
    let view = reader.view.upgrade();
    go_to_source(ws, view, src, window, cx);
}

/// Focuses the tab of `view` with the caret at `src`; its narrowing stays.
fn go_to_source(ws: &mut Workspace, view: Option<Entity<OrgEditor>>, src: usize, window: &mut Window, cx: &mut Context<Workspace>) {
    let panel = view.as_ref().and_then(|v| ws.live_panels(cx).into_iter().find(|p| p.read(cx).editor() == Some(v)));
    let (Some(view), Some(panel)) = (view, panel) else { return ws.message("The source view is closed", cx) };
    ws.reveal_panel(&panel, window, cx);
    let focus = view.read(cx).focus_handle().clone();
    focus.focus(window, cx);
    view.update(cx, |e, cx| e.reveal_point(src, 0.3, cx));
}

impl Workspace {
    /// Writes where the readers among `panels` stand into app data, if that changed.
    pub(crate) fn save_reader_places(&self, panels: &[Entity<TabPanel>], cx: &App) {
        let Some(data) = self.app_data() else { return };
        let entries: Vec<_> = panels
            .iter()
            .filter_map(|p| match &p.read(cx).content {
                TabContent::Preview(r) => r.read(cx).place_entry(),
                _ => None,
            })
            .collect();
        if entries.is_empty() {
            return;
        }
        let mut map = load_places(data);
        let before = map.clone();
        map.extend(entries);
        if map != before {
            if let Ok(text) = serde_json::to_string_pretty(&map) {
                let _ = data.write(PLACES_FILE, &text);
            }
        }
    }
}

/// A missing or unreadable file is an empty map.
fn load_places(data: &AppData) -> BTreeMap<String, serde_json::Value> {
    data.read(PLACES_FILE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// The remembered places of `source`, by template id; an odd entry is left out.
fn places_of(data: &AppData, source: &Path) -> BTreeMap<String, Place> {
    let prefix = format!("{}\t", source.to_string_lossy());
    let place = |v: &serde_json::Value| {
        let zoom = match v.get("zoom")?.as_str()? {
            "fit-width" => Zoom::FitWidth,
            "fit-page" => Zoom::FitPage,
            s => Zoom::Scale(s.parse().ok().filter(|s| (ZOOM_STEPS[0]..=ZOOM_STEPS[ZOOM_STEPS.len() - 1]).contains(s))?),
        };
        Some(Place { anchor: v.get("anchor")?.as_str()?.to_string(), zoom })
    };
    load_places(data).iter().filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_string(), place(v)?))).collect()
}

/// The headings of a compile, each once, in source order.
fn contents_of(marks: &[Mark]) -> Vec<Heading> {
    let mut seen = HashSet::new();
    marks
        .iter()
        .filter_map(|m| m.heading.as_ref())
        .filter(|h| !h.2.is_empty() && seen.insert(h.2.as_str()))
        .map(|(level, title, anchor)| Heading { level: *level, title: title.clone(), anchor: anchor.clone() })
        .collect()
}

/// Releases images once no window is in an update: `drop_image` passes over the one that is.
fn drop_images(images: Vec<Arc<RenderImage>>, cx: &mut App) {
    if !images.is_empty() {
        cx.defer(move |cx| {
            for image in images {
                cx.drop_image(image, None);
            }
        });
    }
}

/// Page `page` as GPUI draws it (BGRA).
fn raster(doc: &pdf::Document, page: usize, px_per_pt: f32) -> Option<Arc<RenderImage>> {
    let r = doc.render_page(page, px_per_pt).ok()?;
    let mut bytes = r.rgba;
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let img = image::RgbaImage::from_raw(r.width, r.height, bytes)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(img)])))
}

/// `preview::close`: closes the active reader's gallery if it is open, else the tab.
pub fn close(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(reader) = ws.reader(cx).filter(|r| r.read(cx).gallery.is_some()) {
        return reader.update(cx, |r, cx| r.toggle_gallery(cx));
    }
    if let (Some(_), Some(panel)) = (ws.reader(cx), ws.focused_panel(cx)) {
        ws.close_panel(panel, window, cx);
    }
}

/// Page 1 of the scope's start in `template`: up to the second level-1 heading, at most
/// `THUMB_MAX_BYTES`, cut at a heading or line.
fn thumbnail(s: Snapshot, source: &Path, stem: &str, template: Option<&Template>, sample: Option<&str>) -> Result<Arc<RenderImage>, String> {
    let template = template.ok_or("No such template")?;
    let mut doc = Document::parse(s.text, &s.defaults);
    let (range, _) = cap_scope(&doc, s.scope, THUMB_MAX_BYTES);
    let second = doc.outline.headlines.iter().filter(|h| h.level == 1 && h.line_start >= range.start).nth(1);
    let end = second.map_or(range.end, |h| h.line_start.min(range.end));
    if end < doc.text.len() {
        doc = Document::parse(doc.text[..end].to_string(), &s.defaults);
    }
    let export = org_to_ir(&doc, s.scope, stem);
    let (assets, _) = assets_of(&export, source, sample);
    let image = pdf::document(&export, template, &assets).and_then(|d| raster(&d, 0, THUMB_PX_PER_PT).ok_or_else(|| "The page could not be drawn".to_string()));
    pdf::evict_cache(MEMO_MAX_AGE);
    image
}

/// The off-thread half: parse, cap, tree, template, images, compile.
fn build(s: Snapshot, source: &Path, stem: &str, sample: Option<&str>, template: Option<Arc<Template>>, remembered: Option<&str>, templates: &Templates) -> Built {
    let mut doc = Document::parse(s.text, &s.defaults);
    let (range, cut) = cap_scope(&doc, s.scope, PREVIEW_MAX_BYTES);
    if cut.is_some() {
        // A prefix: the keywords at the top stay, and so does the index of every heading before the cut.
        doc = Document::parse(doc.text[..range.end].to_string(), &s.defaults);
    }
    let export = org_to_ir(&doc, s.scope, stem);
    let kind = guess_kind(&export);
    let template = template.unwrap_or_else(|| Arc::new(choose_template(&export, remembered, &templates.all).clone()));
    let (assets, not_loaded) = assets_of(&export, source, sample);
    let compiled = pdf::document(&export, &template, &assets).map(|d| {
        let sizes = (0..d.page_count()).filter_map(|i| d.page_size_pt(i)).collect();
        Compiled { marks: d.marks(), sizes, document: Arc::new(d) }
    });
    pdf::evict_cache(MEMO_MAX_AGE);
    Built { template, kind, cut, missing_images: not_loaded, compiled }
}

impl ExportPreview {
    /// The gallery, over the whole reader; after it closes, its backdrop fading out.
    fn gallery_layer(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let key = |part: &str| SharedString::from(format!("reader-gallery-{part}:{}:{}", cx.entity_id(), self.gallery_opens));
        fn cover() -> Div {
            div().absolute().top_0().left_0().size_full()
        }
        let scrim = p.bg.opacity(GALLERY_SCRIM);
        let Some(g) = &self.gallery else {
            return self.gallery_leaving.is_some().then(|| fx::ink_out(key("out"), cx, move |d| cover().bg(scrim).opacity(1.0 - d).into_any_element()));
        };
        let (fade, drop) = (key("fade"), key("drop"));
        let cards: Vec<_> = g
            .items
            .iter()
            .enumerate()
            .map(|(i, Card { id, label, error })| {
                let error = error.clone().or_else(|| self.thumbs_made.get(id).and_then(|m| m.1.clone()));
                let page = match (error, self.model.thumbs.get(id)) {
                    (Some(e), _) => div().p_2().overflow_hidden().text_color(p.accent).child(e).into_any_element(),
                    (None, Some(t)) => {
                        let size = t.image.size(0);
                        let (w, h) = (i32::from(size.width) as f32, i32::from(size.height) as f32);
                        // Never larger than rastered; a wide or tall page is scaled into the box.
                        let fit = (CARD_W / w).min(CARD_PAGE_H / h).min(1.0);
                        img(t.image.clone()).w(px(w * fit)).h(px(h * fit)).into_any_element()
                    }
                    (None, None) => div().text_color(p.muted).child("\u{2026}").into_any_element(),
                };
                let current = self.template_id() == Some(id.as_str());
                let id = id.clone();
                div()
                    .id(("reader-template", i))
                    .w(px(CARD_W))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .border_2()
                    .border_color(if current { p.accent } else { p.border })
                    .rounded(px(4.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |r, _, window, cx| {
                        r.focus.focus(window, cx);
                        r.pick_template(&id, cx);
                    }))
                    .child(div().h(px(CARD_PAGE_H)).w_full().flex().justify_center().items_center().child(page))
                    .child(label.clone())
            })
            .collect();
        let all = div()
            .id("reader-gallery-all")
            .cursor_pointer()
            .text_color(if g.all { p.accent } else { p.muted })
            .on_click(cx.listener(|r, _, window, cx| {
                r.focus.focus(window, cx);
                r.toggle_all(cx);
            }))
            .child(if g.all { "\u{2611} All templates" } else { "\u{2610} All templates" });
        // A definite size, so the effect's wrapper has one too.
        let room = |side: Pixels| px((f32::from(side) - 48.0).max(CARD_W + 48.0));
        let dialog = div()
            .w(room(self.pane.width))
            .h(room(self.pane.height))
            .occlude()
            .flex()
            .flex_col()
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(6.))
            .child(div().flex().justify_between().px_3().py_2().border_b_1().border_color(p.border).child("Templates").child(all))
            .child(div().id("reader-gallery-list").flex_1().min_h_0().overflow_y_scroll().p_3().child(div().flex().flex_wrap().gap_3().children(cards)));
        let close = cx.listener(|r: &mut Self, _: &MouseDownEvent, window, cx| {
            r.focus.focus(window, cx);
            r.toggle_gallery(cx);
        });
        let dialog = fx::drop_in(dialog, drop, DROP_PX, cx);
        Some(fx::ink_in(fade, cx, move |d| {
            let layer = cover().occlude().bg(scrim).opacity(d).flex().justify_center().items_center();
            layer.on_mouse_down(MouseButton::Left, close).child(dialog).into_any_element()
        }))
    }
}

impl Render for ExportPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A new zoom or document changed the item height under the list.
        if let Some(l) = self.layout().filter(|l| self.placed != Some((l.item_h, l.scale))) {
            match self.top_spot() {
                // The same point of the same page stays at the top.
                Some((page, y)) => {
                    let current = self.current;
                    self.show_spot(page, y);
                    self.current = current;
                }
                None => self.set_top(&l, l.item_h * self.current as f32),
            }
        }
        let p = match self.ws.upgrade() {
            Some(w) => w.read(cx).palette(),
            None => return div().into_any_element(),
        };
        let muted = |text: String| div().text_color(p.muted).child(text);
        let notice = self.notice(cx);
        let export = div()
            .id("export-preview-export")
            .debug_selector(|| "export-preview-export".to_string())
            .px_3()
            .py_0p5()
            .rounded(px(6.))
            .bg(p.accent)
            .text_color(p.bg)
            .child("Export");
        let export = match notice {
            Some(_) => export.opacity(0.5),
            None => export.cursor_pointer().on_click(cx.listener(|r, _, window, cx| {
                r.format_menu = false;
                r.run("preview::export", window, cx);
            })),
        };
        let format = FORMATS.iter().find(|f| f.id == self.format).map_or("", |f| f.label);
        let format_btn = div()
            .id("export-preview-format-menu")
            .debug_selector(|| "export-preview-format-menu".to_string())
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_0p5()
            .border_1()
            .border_color(p.border)
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(p.border))
            .on_click(cx.listener(|r, _, _, cx| {
                r.format_menu = !r.format_menu;
                cx.notify();
            }))
            .child(format)
            .child(Icon::new(IconName::ChevronDown).size(px(12.)));
        let format_list = self.format_menu.then(|| {
            let items = ["pdf", "docx", "epub", "html", "md"].into_iter().filter_map(|ext| FORMATS.iter().find(|f| f.extension == ext)).map(|f| {
                let (id, label) = (f.id, f.label);
                let sel: &'static str = f.extension;
                div()
                    .id(SharedString::from(format!("export-preview-format-{sel}")))
                    .debug_selector(move || format!("export-preview-format-{sel}"))
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .when(id == self.format, |d| d.text_color(p.accent))
                    .hover(move |s| s.bg(p.border))
                    .on_click(cx.listener(move |r, _, window, cx| r.export_as(id, window, cx)))
                    .child(label)
            });
            div()
                .debug_selector(|| "export-preview-format-list".to_string())
                .flex()
                .flex_col()
                .py_1()
                .bg(p.bg)
                .border_1()
                .border_color(p.border)
                .rounded(px(6.))
                .children(items)
        });
        let zoom = match self.zoom {
            Zoom::FitWidth => "Fit width".to_string(),
            Zoom::FitPage => "Fit page".to_string(),
            Zoom::Scale(s) => format!("{:.0}%", s * 100.0),
        };
        // A control of the header.
        let control = |id: &'static str, command: &'static str| {
            div().id(id).debug_selector(move || id.to_string()).px_1().cursor_pointer().on_click(cx.listener(move |r, _, window, cx| {
                r.run(command, window, cx);
            }))
        };
        let toggle = if self.zoom == Zoom::FitWidth { "preview::zoom_page" } else { "preview::zoom_width" };
        let zoom = div()
            .flex()
            .gap_1()
            .child(control("export-preview-zoom-out", "preview::zoom_out").child("\u{2212}"))
            .child(control("export-preview-zoom-label", toggle).child(zoom))
            .child(control("export-preview-zoom-in", "preview::zoom_in").child("+"));
        let bar = div()
            .flex()
            .flex_wrap()
            .gap_4()
            .items_center()
            .child(
                div()
                    .id("export-preview-template")
                    .debug_selector(|| "export-preview-template".to_string())
                    .cursor_pointer()
                    .on_click(cx.listener(|r, _, window, cx| {
                        r.run("preview::template_pick", window, cx);
                    }))
                    .child(self.template.as_ref().map_or_else(String::new, |t| t.label.clone())),
            )
            .child(zoom)
            .child(export)
            .child(format_btn)
            .children(self.is_updating().then(|| muted("updating\u{2026}".to_string())));
        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(p.border)
            .child(bar)
            .children(format_list)
            .children(notice.map(|n| div().debug_selector(|| "export-preview-notice".to_string()).text_color(p.accent).child(n)))
            .children(self.cut.map(|(shown, total)| div().text_color(p.accent).child(format!("Preview shows the first {shown} of {total} sections"))))
            .children((!self.missing_images.is_empty()).then(|| {
                div().text_color(p.accent).child(format!("{} images not found: {}", self.missing_images.len(), self.missing_images.join("; ")))
            }))
            .child(muted("Pages show the PDF; HTML, Word and EPUB use the same look.".to_string()));
        let backdrop = if p.dark { p.bg_alt } else { p.border };
        let list = self.layout().map(|l| {
            uniform_list(
                "export-preview-pages",
                self.sizes.len(),
                cx.processor(move |r, range: std::ops::Range<usize>, _, cx| range.map(|page| r.page_item(page, &l, cx)).collect::<Vec<_>>()),
            )
            .track_scroll(&self.scroll)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .size_full()
        });
        // Notes the area the pages have; the reader hears of a change after this frame.
        let this = cx.weak_entity();
        let wheel = cx.weak_entity();
        // Under the gallery the wheel is the gallery's.
        let covered = self.gallery.is_some();
        let measure = canvas(
            move |bounds, window, cx| {
                let dpr = window.scale_factor();
                cx.defer(move |cx| {
                    this.update(cx, |r, cx| r.measured(bounds, dpr, cx)).ok();
                });
            },
            move |bounds, _, window, _| {
                // Ctrl (macOS Cmd) + wheel zooms. Heard on the way down, before the list can scroll.
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || covered || !e.modifiers.secondary(cx) || !bounds.contains(&e.position) {
                        return;
                    }
                    cx.stop_propagation();
                    let dy = f32::from(e.delta.pixel_delta(window.line_height()).y);
                    if dy != 0.0 {
                        let command = if dy > 0.0 { "preview::zoom_in" } else { "preview::zoom_out" };
                        wheel.update(cx, |r, cx| r.run(command, window, cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let indicator = (!self.sizes.is_empty()).then(|| {
            div().absolute().right_3().bottom_2().px_2().bg(p.bg).border_1().border_color(p.border).rounded(px(4.)).child(self.indicator())
        });
        let pages = div()
            .debug_selector(|| "export-preview-pages".to_string())
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(backdrop)
            .on_scroll(cx.listener(|_, _, _, cx| {
                let this = cx.weak_entity();
                // After the list has moved.
                cx.defer(move |cx| {
                    this.update(cx, |r, cx| r.scrolled(cx)).ok();
                });
            }))
            .child(measure)
            .children(list)
            .children(indicator);
        let contents = self.contents_open.then(|| {
            let current = self.current_heading();
            let top_level = self.contents.iter().map(|h| h.level).min().unwrap_or(1);
            let (accent, marked) = (p.accent, p.bg_alt);
            let rows = uniform_list(
                "export-preview-contents-list",
                self.contents.len(),
                cx.processor(move |r, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|i| {
                            let h = r.contents.get(i)?;
                            let indent = 8.0 + 12.0 * (h.level - top_level.min(h.level)).min(12) as f32;
                            let row = div()
                                .id(("export-preview-heading", i))
                                .w_full()
                                .py_1()
                                .pl(px(indent))
                                .pr_2()
                                .truncate()
                                .cursor_pointer()
                                .on_click(cx.listener(move |r, _, _, cx| r.contents_jump(i, cx)))
                                .child(h.title.clone());
                            Some(if current == Some(i) { row.text_color(accent).bg(marked) } else { row })
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.contents_scroll)
            .size_full();
            div()
                .debug_selector(|| "export-preview-contents".to_string())
                .w(px(CONTENTS_W))
                .flex_shrink_0()
                .h_full()
                .border_r_1()
                .border_color(p.border)
                .child(rows)
        });
        let body = div().flex().flex_1().min_h_0().children(contents).child(pages);
        // An error stands over the last good pages.
        let error = self.model.sizes.as_ref().err().map(|e| div().px_3().py_2().child(e.clone()));
        let gallery = self.gallery_layer(&p, cx);
        div()
            .id("export-preview")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(p.ui_font)
            .text_size(px(12.))
            .track_focus(&self.focus)
            .key_context(en_ext::EXPORT_PREVIEW)
            // A press on a page or between them brings the keys here.
            .on_mouse_down(MouseButton::Left, cx.listener(|r, _, window, cx| r.focus.focus(window, cx)))
            .child(header)
            .children(error)
            .child(body)
            .children(gallery)
            .into_any_element()
    }
}
