//! Link hover previews, the wiring (#264): delay, off-thread read and the card's state. The editor reports the
//! hovered link, the renderer draws `Workspace::link_card`. Read-only: nothing moves, opens or records a place.
use crate::link_preview::{plan, preview, Find, Need, Preview, Show, Sources};
use crate::open::read_document;
use crate::theme::Palette;
use crate::workspace::Workspace;
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{Defaults, Document};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The card to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCard {
    /// The editor the hovered link is in.
    pub editor: EntityId,
    /// Where the link is, in window coordinates, as the caller of `link_hover` gave it.
    pub anchor: Point<Pixels>,
    /// `Err` is the whole "Not found: …" line.
    pub body: Result<Preview, String>,
}

#[derive(Default)]
pub(crate) struct HoverState {
    /// Bumped by every hover and leave; an answer for an older one is dropped.
    generation: u64,
    /// The delay and the read in flight; dropping it cancels both.
    task: Option<Task<()>>,
    card: Option<LinkCard>,
}

/// What the UI thread can answer itself, and what has to be read first.
enum Answer {
    Card(Result<Preview, String>),
    Read(PathBuf, Find, Defaults),
}

fn not_found(what: String) -> String {
    format!("Not found: {what}")
}

impl Workspace {
    /// The mouse is now on the link `target` (as in `EditorEvent::FollowLink`) of `editor`. Call it only when the
    /// hovered link changes, and `link_leave` when the mouse is on none.
    pub fn link_hover(&mut self, editor: &Entity<OrgEditor>, target: String, anchor: Point<Pixels>, cx: &mut Context<Self>) {
        self.link_leave(cx);
        if !self.settings.link_previews {
            return;
        }
        let generation = self.hover.generation;
        let delay = Duration::from_millis(self.settings.link_preview_delay_ms.into());
        let editor = editor.downgrade();
        self.hover.task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await; // gate: allowed (a hover delay, not motion)
            }
            let Some(editor) = editor.upgrade() else { return };
            let Ok(Some(answer)) = this.update(cx, |w, cx| (w.hover.generation == generation).then(|| w.hover_answer(&editor, &target, cx)).flatten())
            else {
                return;
            };
            let body = match answer {
                Answer::Card(body) => body,
                Answer::Read(path, find, defaults) => {
                    cx.background_spawn(async move {
                        let read = read_document(&path, &defaults).map_err(|_| not_found(format!("{} cannot be read", path.display())))?;
                        preview(&read.doc, &path, &find).map_err(not_found)
                    })
                    .await
                }
            };
            this.update(cx, |w, cx| {
                if w.hover.generation == generation {
                    w.hover.card = Some(LinkCard { editor: editor.entity_id(), anchor, body });
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The mouse left the link: no card, and nothing pending shows one.
    pub fn link_leave(&mut self, cx: &mut Context<Self>) {
        self.hover.generation += 1;
        self.hover.task = None;
        if self.hover.card.take().is_some() {
            cx.notify();
        }
    }

    /// `link_leave` from the host's side (tab switch or close, previews off): the editors forget their link too,
    /// so hovering it again shows it again.
    pub(crate) fn link_dismiss(&mut self, cx: &mut Context<Self>) {
        self.link_leave(cx);
        for p in self.live_panels(cx) {
            if let Some(e) = p.read(cx).editor().cloned() {
                e.update(cx, |e, _| e.forget_link_hover());
            }
        }
    }

    /// The card beside its link, kept inside the window. It takes no hitbox and no focus: a hitbox would count
    /// as the mouse leaving the editor.
    pub(crate) fn link_card_el(&self, p: Palette) -> Option<AnyElement> {
        let card = self.link_card()?;
        let body = div()
            .debug_selector(|| "link-card".to_string())
            .max_w(px(360.))
            .px_3()
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .rounded(px(6.))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_alt)
            .shadow_md()
            .font_family(p.ui_font)
            .text_size(px(13.))
            .text_color(p.fg);
        let body = match &card.body {
            Err(missing) => body.child(div().text_color(p.muted).child(missing.clone())),
            Ok(c) => {
                let colors = crate::theme::keyword_colors(&self.settings.todo_faces);
                let chip = c.todo.as_ref().map(|k| {
                    let done = self.defaults().todo.iter().any(|s| s.done.contains(k));
                    let chip = crate::theme::keyword_chip(&p, k, done, &colors);
                    div().flex_none().px_1().rounded(px(4.)).bg(chip.bg).text_color(chip.fg).child(k.clone())
                });
                let tags = (!c.tags.is_empty()).then(|| div().text_color(p.muted).child(format!(":{}:", c.tags.join(":"))));
                body.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .children(chip)
                        .child(div().min_w_0().font_weight(FontWeight::BOLD).text_color(p.headings[0]).child(c.title.clone()))
                        .children(tags),
                )
                .children(c.lines.iter().map(|l| div().text_color(p.muted).child(l.clone())))
            }
        };
        Some(deferred(anchored().position(card.anchor).anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.)).child(body)).into_any_element())
    }

    pub fn link_card(&self) -> Option<&LinkCard> {
        self.hover.card.as_ref()
    }

    /// `None`: no card for this link.
    fn hover_answer(&self, editor: &Entity<OrgEditor>, target: &str, cx: &App) -> Option<Answer> {
        let from = editor.read(cx).path(cx)?;
        let editors: Vec<(PathBuf, Entity<OrgEditor>)> = self
            .live_panels(cx)
            .into_iter()
            .filter_map(|p| Some((p.read(cx).path()?.to_path_buf(), p.read(cx).editor()?.clone())))
            .collect();
        let open: Vec<(PathBuf, &Document)> = editors.iter().map(|(p, e)| (p.clone(), e.read(cx).document(cx))).collect();
        let exists = |p: &Path| p.exists();
        let sources = Sources { open: &open, index: self.index(), root: self.root(), home: self.home(), exists: &exists };
        Some(match plan(target, from, &sources) {
            Show::NoCard => return None,
            Show::NotFound(what) => Answer::Card(Err(not_found(what))),
            Show::Show(Need::Disk { path, search }) => Answer::Read(path, search, self.defaults()),
            Show::Show(Need::Live { path, search }) => {
                let (_, doc) = open.iter().find(|(p, _)| *p == path)?;
                Answer::Card(preview(doc, &path, &search).map_err(not_found))
            }
        })
    }
}
