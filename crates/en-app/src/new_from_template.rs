//! Sample documents and "New from Template" (plan 11, Task 10h). A sample tab is a read-only view of a
//! buffer with no path, so nothing can save it. A new file is written only by `org_store::save` with
//! `Expect::Absent`, inside the Org folder: it never replaces, and creates no folder.
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::dock::TabContent;
use crate::export_job::remember_template;
use crate::open::{read_document, OpenError, Opened};
use crate::user_templates::Templates;
use crate::view_memory;
use crate::workspace::Workspace;
use en_editor::{Buffer, OrgEditor};
use gpui_kit::*;
use org_core::{Defaults, Document};
use org_export::ir::{org_to_ir, Kind, Node, Scope};
use org_export::Template;
use org_store::{Expect, SaveError, SaveRequest};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const READ_ONLY: &str = "A sample is read-only: use File \u{203a} New from Template to make your own";
const OUTSIDE: &str = "New files go inside your Org folder";

/// `app::sample_documents`: opens a template's sample, with the reader beside it.
pub fn sample_documents(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    pick_template(ws, "Sample: ", open_sample, window, cx);
}

/// `app::new_from_template`: asks for a template, then for the new file's path.
pub fn new_from_template(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    pick_template(ws, "New from template: ", ask_path, window, cx);
}

type Picked = fn(&mut Workspace, Arc<Template>, &mut Window, &mut Context<Workspace>);

/// Asks for one of the templates that have a sample. User templates are read off the UI thread.
fn pick_template(ws: &mut Workspace, prompt: &'static str, then: Picked, window: &mut Window, cx: &mut Context<Workspace>) {
    let data_dir = ws.app_data().map(|d| d.dir.clone());
    let loaded = cx.background_spawn(async move { Templates::load(data_dir.as_deref()) });
    cx.spawn_in(window, async move |this, cx| {
        let mut templates = loaded.await.all;
        templates.retain(|t| t.sample.is_some());
        this.update_in(cx, |w, window, cx| {
            let candidates = templates
                .iter()
                .map(|t| Candidate {
                    text: t.label.clone(),
                    annotation: t.user.then(|| "yours".to_string()),
                    payload: Payload::Key(t.id.clone()),
                })
                .collect();
            let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                let Accepted::Candidate(Candidate { payload: Payload::Key(id), .. }) = a else { return };
                if let Some(t) = templates.iter().find(|t| t.id == id) {
                    then(w, Arc::new(t.clone()), window, cx);
                }
            });
            let sources = vec![Source { name: "Templates", narrow: None, candidates }];
            w.abort_minibuffer_if("export-template", window, cx);
            w.completing_read(Request::new(prompt, "export-template", sources, accept), window, cx);
        })
        .ok();
    })
    .detach();
}

fn open_sample(ws: &mut Workspace, template: Arc<Template>, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(text) = template.sample.clone() else { return };
    let defaults = ws.defaults();
    let doc = Document::parse(text, &defaults);
    let theme = ws.editor_theme_now();
    let initial = view_memory::initial_for(&Default::default(), ws.root(), Path::new(""), &doc.text, &doc.settings, ws.settings().default_fold.clone());
    let ed = cx.new(|cx| {
        let mut e = OrgEditor::new(doc, None, initial, theme, cx);
        e.set_defaults(defaults, cx);
        e.set_read_only(true, cx);
        ws.setup_view(&mut e, cx);
        e
    });
    ws.samples.retain(|(b, _)| b.upgrade().is_some());
    ws.samples.push((ed.read(cx).buffer().downgrade(), template.id.clone()));
    let panel = ws.editor_panel(&ed, None, window, cx);
    panel.update(cx, |p, _| p.title_override = Some(format!("Sample: {}", template.label).into()));
    ws.panels.push(panel.clone());
    ws.place(&panel, window, cx);
    ws.reveal_panel(&panel, window, cx);
    crate::export_preview::open_in(ws, Some(template), window, cx);
}

/// The file name a new document is offered.
fn suggested(template: &Template) -> String {
    format!("{}.org", template.id.trim_start_matches("user:"))
}

fn ask_path(ws: &mut Workspace, template: Arc<Template>, window: &mut Window, cx: &mut Context<Workspace>) {
    let root = ws.root().to_path_buf();
    let asked = ws.export_picker().pick(&root, &suggested(&template), cx);
    cx.spawn_in(window, async move |this, cx| {
        let picked = match asked.await {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => {
                this.update(cx, |w, cx| w.message(format!("The save dialog failed: {e}"), cx)).ok();
                return;
            }
        };
        let Ok(defaults) = this.update(cx, |w, _| w.defaults()) else { return };
        let sample = template.clone();
        let made = cx.background_spawn(async move { create(&root, &picked, &sample, &defaults) }).await;
        this.update_in(cx, |w, window, cx| match made {
            Ok(made) => created(w, made, template, window, cx),
            Err(why) => w.message(why, cx),
        })
        .ok();
    })
    .detach();
}

/// A file just written.
struct Made {
    /// Under the Org folder as the workspace spells it.
    path: PathBuf,
    opened: Result<Opened, OpenError>,
    links_images: bool,
}

/// Writes `template`'s sample to `picked` (plus `.org` when it lacks it), or says why not. Off the UI
/// thread.
fn create(root: &Path, picked: &Path, template: &Template, defaults: &Defaults) -> Result<Made, String> {
    let sample = template.sample.as_deref().ok_or("This template has no sample")?;
    let typed = picked.file_name().ok_or("No file name; nothing was written")?;
    let mut name = typed.to_os_string();
    if !typed.to_string_lossy().ends_with(".org") {
        name.push(".org");
    }
    let shown = name.to_string_lossy().into_owned();
    // The file does not exist yet: containment is decided on its folder.
    let parent = picked.parent().filter(|p| p.is_absolute()).ok_or(OUTSIDE)?;
    let parent = parent.canonicalize().map_err(|_| format!("The folder of {shown} does not exist; nothing was written"))?;
    let real_root = root.canonicalize().map_err(|e| format!("The Org folder cannot be read: {e}"))?;
    let rel = parent.strip_prefix(&real_root).map_err(|_| OUTSIDE)?.join(&name);
    // The name as typed too: `.org` after `x~` or `#x#` would hide what it is.
    let typed = typed.to_string_lossy();
    let special = typed.starts_with('.')
        || (typed.len() >= 2 && typed.starts_with('#') && typed.ends_with('#'))
        || typed.ends_with('~')
        || typed.ends_with(".emacsnext-tmp");
    if special || !org_index::is_indexed_path(&rel) {
        return Err(format!("{typed} is a name the Org folder ignores; nothing was written"));
    }
    let target = real_root.join(&rel);
    org_store::save(&SaveRequest { path: &target, text: sample, expect: &Expect::Absent, lossy: false, ignore_lock: false })
        .map_err(|e| match e {
            SaveError::Conflict(_) => format!("{shown} exists; nothing was written"),
            SaveError::Locked(_) => format!("{shown} is locked by Emacs; nothing was written"),
            SaveError::Lossy => format!("{shown} is not UTF-8; nothing was written"),
            SaveError::Protected(why) => format!("Protected, nothing was written: {why}"),
            SaveError::Io(why) => why,
        })?;
    let path = root.join(&rel);
    let export = org_to_ir(&Document::parse(sample.to_string(), defaults), Scope::File, "");
    Ok(Made { opened: read_document(&path, defaults), links_images: has_image(&export.root), path })
}

fn has_image(node: &Node) -> bool {
    matches!(node.kind, Kind::Image(_)) || node.children.iter().any(has_image)
}

/// Opens the new file with the reader beside it, in the template it was made from.
fn created(ws: &mut Workspace, made: Made, template: Arc<Template>, window: &mut Window, cx: &mut Context<Workspace>) {
    let name = made.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // A built-in sample names itself in `#+EXPORT_TEMPLATE`; a user's may not, so the pick is
    // remembered for an export to take.
    let remembered = ws.app_data().filter(|_| template.user).map(|d| remember_template(d, &made.path, &template.id));
    ws.opened(made.path.clone(), made.opened, window, cx);
    // A file that could not be read back has no tab: no reader of whatever is active instead.
    if ws.editor().and_then(|e| e.read(cx).path(cx)) == Some(&made.path) {
        crate::export_preview::open_in(ws, Some(template), window, cx);
    }
    let mut echo = format!("Created {name}");
    if made.links_images {
        echo.push_str(" (sample images are not copied)");
    }
    if let Some(Err(e)) = remembered {
        echo.push_str(&format!("; template not remembered: {e}"));
    }
    ws.message(echo, cx);
}

impl Workspace {
    /// The template of the sample `buffer` holds, if it is a sample's.
    pub(crate) fn sample_of(&self, buffer: &WeakEntity<Buffer>) -> Option<&str> {
        self.samples.iter().find(|(b, _)| b == buffer).map(|(_, id)| id.as_str())
    }

    /// The active tab shows a sample or its reader: says that it cannot be saved.
    pub(crate) fn refuse_sample_save(&mut self, cx: &mut Context<Self>) -> bool {
        let buffer = self.focused_panel(cx).and_then(|p| match &p.read(cx).content {
            TabContent::Editor(e) => Some(e.read(cx).buffer().downgrade()),
            TabContent::Preview(r) => Some(r.read(cx).buffer().clone()),
            _ => None,
        });
        let sample = buffer.is_some_and(|b| self.sample_of(&b).is_some());
        if sample {
            self.message(READ_ONLY, cx);
        }
        sample
    }
}

