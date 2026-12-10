//! Plan 10, Task 9: a pane listing the headings of the file view focused last, marking the one that owns its
//! caret. The rows are heading numbers; titles are read from the live document as they are drawn.
use gpui_kit::component::scroll::ScrollableElement as _;
use crate::workspace::Workspace;
use en_editor::{Buffer, BufferEvent, OrgEditor};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;

const ROW_H: f32 = 24.;
const INDENT: f32 = 14.;
const CHEVRON_W: f32 = 14.;

struct Followed {
    view: WeakEntity<OrgEditor>,
    id: EntityId,
    _sub: Subscription,
}

pub struct OutlinePane {
    ws: WeakEntity<Workspace>,
    pub focus: FocusHandle,
    followed: Option<Followed>,
    /// Heading numbers, in file order.
    rows: Vec<usize>,
    /// The rows (by heading number) with headings under them.
    parents: HashSet<usize>,
    /// Folded in the pane only, by outline path, so an edit above does not move it to another heading.
    collapsed: HashSet<Vec<String>>,
    /// The collapsed rows by heading number, so drawing walks no paths.
    closed: HashSet<usize>,
    /// The lowest level listed: the one drawn without indent.
    base: usize,
    /// The heading owning the followed view's caret.
    current: Option<usize>,
    /// What the rows were built for: the view's narrowed heading and the buffer's version.
    narrowed: Option<usize>,
    version: u64,
    rebuilds: usize,
    scroll: UniformListScrollHandle,
}

fn title(doc: &org_core::Document, heading: usize) -> Option<String> {
    let h = doc.outline.headlines.get(heading)?;
    Some(doc.text[h.title.clone()].trim().to_string())
}

fn path_of(doc: &org_core::Document, heading: usize) -> Vec<String> {
    org_core::outline_path(&doc.outline, &doc.text, heading).into_iter().map(str::to_string).collect()
}

impl OutlinePane {
    pub fn new(ws: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        OutlinePane {
            ws,
            focus: cx.focus_handle(),
            followed: None,
            rows: Vec::new(),
            parents: HashSet::new(),
            collapsed: HashSet::new(),
            closed: HashSet::new(),
            base: 1,
            current: None,
            narrowed: None,
            version: 0,
            rebuilds: 0,
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn view(&self) -> Option<Entity<OrgEditor>> {
        self.followed.as_ref()?.view.upgrade()
    }

    /// Lists `view`'s headings from now on (`None`: no file is open).
    pub(crate) fn follow(&mut self, view: Option<Entity<OrgEditor>>, cx: &mut Context<Self>) {
        if self.followed.as_ref().map(|f| f.id) == view.as_ref().map(|v| v.entity_id()) {
            return;
        }
        let old = self.view().map(|v| v.read(cx).buffer().entity_id());
        if old != view.as_ref().map(|v| v.read(cx).buffer().entity_id()) {
            self.collapsed.clear();
        }
        self.followed = view.map(|v| {
            let buffer: Entity<Buffer> = v.read(cx).buffer().clone();
            let sub = cx.subscribe(&buffer, |this, _, ev: &BufferEvent, cx| {
                if let BufferEvent::Edited { heads_changed } = ev {
                    if *heads_changed {
                        this.rebuild(cx);
                    } else if let Some(v) = this.view() {
                        this.version = v.read(cx).version(cx);
                    }
                    this.mark(cx);
                    // A title may have changed.
                    cx.notify();
                }
            });
            Followed { view: v.downgrade(), id: v.entity_id(), _sub: sub }
        });
        self.rebuild(cx);
        self.mark(cx);
        cx.notify();
    }

    /// The view `ed` moved its point, re-rowed or was given a new document.
    pub(crate) fn heard(&mut self, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        if self.followed.as_ref().map(|f| f.id) != Some(ed.entity_id()) {
            return;
        }
        let e = ed.read(cx);
        // A reload or a re-parse leaves no `Change` and says no `Edited`.
        let swapped = e.version(cx) != self.version && e.buffer().read(cx).last_change().is_none();
        if swapped || e.narrowed_heading(cx) != self.narrowed {
            self.rebuild(cx);
            cx.notify();
        }
        self.mark(cx);
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.rebuilds += 1;
        self.rows.clear();
        self.parents.clear();
        self.closed.clear();
        let Some(ed) = self.view() else { return };
        let e = ed.read(cx);
        self.narrowed = e.narrowed_heading(cx);
        self.version = e.version(cx);
        let doc = e.document(cx);
        let heads = &doc.outline.headlines;
        let all: Range<usize> = match self.narrowed {
            Some(root) => {
                let under = heads[root + 1..].iter().take_while(|h| h.level > heads[root].level).count();
                root..root + 1 + under
            }
            None => 0..heads.len(),
        };
        // The level of the collapsed heading whose subtree is being skipped.
        let mut hidden: Option<usize> = None;
        for i in all.clone() {
            let level = heads[i].level;
            if hidden.is_some_and(|l| level > l) {
                continue;
            }
            hidden = None;
            self.base = if self.rows.is_empty() { level } else { self.base.min(level) };
            self.rows.push(i);
            if i + 1 < all.end && heads[i + 1].level > level {
                self.parents.insert(i);
                if !self.collapsed.is_empty() && self.collapsed.contains(&path_of(doc, i)) {
                    hidden = Some(level);
                    self.closed.insert(i);
                }
            }
        }
    }

    /// Reads the caret's heading from the view, and scrolls its row into view when it changed.
    fn mark(&mut self, cx: &mut Context<Self>) {
        let current = self.view().and_then(|v| {
            let e = v.read(cx);
            org_core::heading_index_at(&e.document(cx).outline, e.point())
        });
        if current != self.current {
            self.current = current;
            if let Some(row) = self.marked_row() {
                self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            }
            cx.notify();
        }
    }

    /// The row of the heading owning the caret, or of the collapsed heading that hides it.
    pub fn marked_row(&self) -> Option<usize> {
        let current = self.current?;
        self.rows.partition_point(|&h| h <= current).checked_sub(1)
    }

    /// The rows' titles, as drawn.
    pub fn titles(&self, cx: &App) -> Vec<String> {
        let Some(ed) = self.view() else { return Vec::new() };
        let doc = ed.read(cx).document(cx);
        self.rows.iter().filter_map(|&h| title(doc, h)).collect()
    }

    /// How many times the rows were built.
    pub fn rebuilds(&self) -> usize {
        self.rebuilds
    }

    /// A click on row `row`: the followed view goes to that heading and takes focus.
    pub fn activate(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(&heading), Some(ed), Some(ws)) = (self.rows.get(row), self.view(), self.ws.upgrade()) else { return };
        // Deferred: the workspace reads this pane while it follows the focus.
        window.defer(cx, move |window, cx| {
            ws.update(cx, |w, cx| w.outline_jump(&ed, heading, window, cx));
        });
    }

    /// A click on a chevron.
    fn flip(&mut self, heading: usize, cx: &mut Context<Self>) {
        let Some(ed) = self.view() else { return };
        let doc = ed.read(cx).document(cx);
        if heading >= doc.outline.headlines.len() {
            return;
        }
        let path = path_of(doc, heading);
        if !self.collapsed.remove(&path) {
            self.collapsed.insert(path);
        }
        self.rebuild(cx);
        cx.notify();
    }
}

impl Render for OutlinePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.ws.upgrade() else { return div().into_any_element() };
        let p = ws.read(cx).palette();
        let me = cx.entity();
        let list = uniform_list("outline-rows", self.rows.len(), move |range, _, cx| {
            let this = me.read(cx);
            let Some(ed) = this.view() else { return Vec::new() };
            let doc = ed.read(cx).document(cx);
            let heads = &doc.outline.headlines;
            let marked = this.marked_row();
            range
                .filter_map(|row| {
                    let heading = *this.rows.get(row)?;
                    let level = heads.get(heading)?.level;
                    let chevron = this.parents.contains(&heading).then(|| {
                        let open = !this.closed.contains(&heading);
                        let me = me.clone();
                        div()
                            .id(("outline-chevron", row))
                            .child(Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight }).size(px(11.)))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                me.update(cx, |t, cx| t.flip(heading, cx));
                            })
                    });
                    let me = me.clone();
                    Some(
                        div()
                            .id(("outline-row", row))
                            .h(px(ROW_H))
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1()
                            .pl(px(8. + INDENT * level.saturating_sub(this.base) as f32))
                            .pr_2()
                            .bg(if marked == Some(row) { p.selection } else { p.bg })
                            .text_color(p.fg)
                            .child(div().w(px(CHEVRON_W)).flex_none().text_color(p.muted).children(chevron))
                            .child(div().flex_1().min_w_0().truncate().child(title(doc, heading)?))
                            .on_click(move |_, window, cx| me.update(cx, |t, cx| t.activate(row, window, cx))),
                    )
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .id("outline-pane")
            .size_full()
            .bg(p.bg)
            .py_1()
            .font_family(p.ui_font)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .child(div().relative().size_full().child(list).vertical_scrollbar(&self.scroll))
            .into_any_element()
    }
}
