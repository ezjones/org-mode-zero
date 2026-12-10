//! Panes (plan 10): a pane is a tab group, a view is a tab. A file shown in several views is one buffer.
use crate::workspace::{JumpTo, Workspace};
use crate::{
    dock::{TabContent, TabPanel},
    outline_pane::OutlinePane,
    theme,
};
use en_editor::{Buffer, MotionEvent, OrgEditor};
use gpui_kit::base::Placement;
use gpui_kit::component::dock::{DockPlacement, InsertTarget, NodeId, PaneNode, PaneRef, PanelId};
use gpui_kit::*;
use std::path::{Path, PathBuf};

/// Where a split puts the new pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDir {
    Below,
    Right,
}

/// A resize command: of the focused pane, or (`Balance`) of every split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resize {
    Taller,
    Wider,
    Narrower,
    Balance,
}

/// How much of its split one resize moves a divider.
pub const RESIZE_STEP: f32 = 0.05;
/// A resize never takes a pane below this.
pub const MIN_PANE_PX: f32 = 160.;

/// How wide the outline pane opens.
pub const OUTLINE_PANE_PX: f32 = 280.;
/// The agenda pane's share of the width of the pane it is split from.
pub const AGENDA_PANE_SHARE: f32 = 0.4;

/// The alpha of the scrim over a pane that is not focused.
pub const INACTIVE_SCRIM: f32 = 0.3;

/// A split with at least two children: its node, axis, and each child's size along the axis.
struct SplitSizes {
    node: NodeId,
    axis: Axis,
    sizes: Vec<f32>,
    /// The child holding the pane asked about, if one does.
    holds: Option<usize>,
}

fn tab_nodes(node: &PaneNode, out: &mut Vec<NodeId>) {
    match node.kind() {
        PaneRef::Tabs { .. } => out.push(node.id()),
        PaneRef::Split { children, .. } => children.iter().for_each(|c| tab_nodes(c, out)),
    }
}

impl Workspace {
    /// The live panels showing `path`, in open order.
    pub fn views_of(&self, path: &Path, cx: &App) -> Vec<Entity<TabPanel>> {
        self.live(cx).into_iter().filter(|p| p.read(cx).path() == Some(path) && p.read(cx).editor().is_some()).collect()
    }

    /// The panel of `view_for`: the focused view of `path`, else the most recently focused, else the first.
    pub(crate) fn panel_for(&self, path: &Path, cx: &App) -> Option<Entity<TabPanel>> {
        let views = self.views_of(path, cx);
        let by_id = |id: &EntityId| views.iter().find(|p| p.entity_id() == *id);
        let focused = self.focused.as_ref().and_then(by_id);
        focused.or_else(|| self.focus_order.iter().rev().find_map(by_id)).or_else(|| views.first()).cloned()
    }

    /// The view the workspace reads and drives for `path`.
    pub fn view_for(&self, path: &Path, cx: &App) -> Option<Entity<OrgEditor>> {
        self.panel_for(path, cx)?.read(cx).editor().cloned()
    }

    /// The one buffer behind every view of `path`.
    pub fn buffer_of(&self, path: &Path, cx: &App) -> Option<Entity<Buffer>> {
        self.view_for(path, cx).map(|e| e.read(cx).buffer().clone())
    }

    /// The open files, once each, in open order.
    pub fn buffer_paths(&self, cx: &App) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = Vec::new();
        for p in self.tab_paths(cx) {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        paths
    }

    pub fn pane_count(&self, cx: &App) -> usize {
        self.group_count(cx)
    }

    /// The panes in layout order (the order `other_pane` walks).
    pub fn pane_order(&self, cx: &App) -> Vec<NodeId> {
        let mut order = Vec::new();
        if let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) {
            tree.root().walk(&mut |n| {
                if matches!(n.kind(), PaneRef::Tabs { panels, .. } if !panels.is_empty()) {
                    order.push(n.id());
                }
            });
        }
        order
    }

    /// A pane's tabs in tab order, and which of them it shows.
    fn pane_tabs(&self, node: NodeId, cx: &App) -> (Vec<Entity<TabPanel>>, Option<Entity<TabPanel>>) {
        let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) else { return Default::default() };
        let Some(PaneRef::Tabs { panels, active_ix }) = tree.find_node(node).map(|n| n.kind()) else { return Default::default() };
        let live = self.live(cx);
        let find = |id: &PanelId| live.iter().find(|p| PanelId::from(p.entity_id()) == *id).cloned();
        (panels.iter().filter_map(find).collect(), panels.get(active_ix).and_then(find))
    }

    /// The focused tab, its pane, and where that pane is in `order`.
    fn focused_pane(&self, order: &[NodeId], cx: &App) -> Option<(Entity<TabPanel>, NodeId, usize)> {
        let cur = self.focused_panel(cx)?;
        let node = self.group_node_of(&cur, cx)?;
        let at = order.iter().position(|n| *n == node)?;
        Some((cur, node, at))
    }

    /// Moves every tab of `from` into `to`; the emptied pane goes with the last one (the dock drops it). A view
    /// of a file `to` already shows is closed instead, the way any view but a file's last one closes.
    fn merge_pane(&mut self, from: NodeId, to: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        for p in self.pane_tabs(from, cx).0 {
            // The outline is a pane of its own: it closes rather than becoming a file pane's tab.
            if matches!(p.read(cx).content, TabContent::Outline(_)) {
                self.close_panel(p, window, cx);
                continue;
            }
            let path = p.read(cx).editor().and(p.read(cx).path()).map(Path::to_path_buf);
            let shown = path.is_some_and(|path| {
                self.pane_tabs(to, cx).0.iter().any(|q| q.read(cx).editor().is_some() && q.read(cx).path() == Some(&*path))
            });
            if shown {
                self.close_panel(p, window, cx);
            } else {
                let id = PanelId::from(p.entity_id());
                let target = InsertTarget::Tabs { node: to, ix: None, activate: false };
                self.dock.update(cx, |d, cx| d.move_panel(id, target, window, cx));
            }
        }
    }

    /// `pane_order` without the outline's pane, unless that pane is `keep`.
    fn file_panes(&self, keep: Option<NodeId>, cx: &App) -> Vec<NodeId> {
        let mut order = self.pane_order(cx);
        order.retain(|n| Some(*n) == keep || !self.pane_tabs(*n, cx).1.is_some_and(|p| matches!(p.read(cx).content, TabContent::Outline(_))));
        order
    }

    /// Closes the focused pane: its tabs join the pane before it (the first pane's join the next one).
    pub fn delete_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The outline takes no tabs, so it is no neighbour (focused itself, it just closes).
        let focused = self.focused_panel(cx).and_then(|p| self.group_node_of(&p, cx));
        let order = self.file_panes(focused, cx);
        let Some((_, node, at)) = self.focused_pane(&order, cx).filter(|_| order.len() > 1) else {
            return self.message("Attempt to delete minibuffer or sole ordinary window", cx);
        };
        let to = order[if at > 0 { at - 1 } else { 1 }];
        let keep = self.pane_tabs(to, cx).1;
        self.panes_hold = true;
        self.merge_pane(node, to, window, cx);
        if let Some(p) = keep {
            self.reveal_panel(&p, window, cx);
        }
        self.panes_hold = false;
        self.sync_panes(cx);
    }

    /// Every other pane's tabs join the focused one.
    pub fn only_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.pane_order(cx);
        // From the outline, the pane of the file it follows is the one kept.
        let Some(cur) = self.file_side_panel(cx) else { return };
        let Some(node) = self.group_node_of(&cur, cx) else { return };
        self.panes_hold = true;
        for other in order.into_iter().filter(|n| *n != node) {
            self.merge_pane(other, node, window, cx);
        }
        self.reveal_panel(&cur, window, cx);
        self.panes_hold = false;
        self.sync_panes(cx);
    }

    /// Focuses the next pane in layout order, wrapping.
    pub fn other_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.pane_order(cx);
        let Some((_, _, at)) = self.focused_pane(&order, cx) else { return };
        if let Some(p) = self.pane_tabs(order[(at + 1) % order.len()], cx).1 {
            self.reveal_panel(&p, window, cx);
        }
    }

    /// A new pane below or right of the focused one, with a new view of the focused file's buffer (from a tab
    /// that is not a file: of the file focused last). Nothing is read from disk, the file keeps its state, and
    /// focus stays where it was.
    pub fn split_pane(&mut self, dir: SplitDir, window: &mut Window, cx: &mut Context<Self>) {
        let cur = self.focused_panel(cx);
        let live = self.live(cx);
        let file = |p: &Entity<TabPanel>| {
            let p = p.read(cx);
            Some((p.editor()?.clone(), p.path()?.to_path_buf()))
        };
        let shown = cur
            .as_ref()
            .and_then(file)
            .or_else(|| self.focus_order.iter().rev().find_map(|id| live.iter().find(|p| p.entity_id() == *id).and_then(file)))
            .or_else(|| live.iter().find_map(file));
        let (Some(cur), Some((src, path))) = (cur, shown) else {
            return self.message("No file to show in a new pane", cx);
        };
        // With the outline focused, the file's pane is the one split.
        let Some(node) = self.file_side_panel(cx).and_then(|p| self.group_node_of(&p, cx)) else { return };
        let panel = self.new_view_panel(&src, path, window, cx);
        let placement = match dir {
            SplitDir::Below => Placement::Bottom,
            SplitDir::Right => Placement::Right,
        };
        self.add_to_dock(&panel, Some(InsertTarget::Split { node, placement, size: None }), window, cx);
        self.split_done(node, &panel, dir == SplitDir::Below, cx);
        self.reveal_panel(&cur, window, cx);
    }

    /// Tells motion that `panel` now sits in a pane split off `pane`.
    fn split_done(&self, pane: NodeId, panel: &Entity<TabPanel>, below: bool, cx: &mut Context<Self>) {
        if let Some(new) = self.group_node_of(panel, cx) {
            cx.emit(MotionEvent::PaneSplit { pane: pane.as_u64(), new_pane: new.as_u64(), below });
        }
    }

    fn outline_panel(&self, cx: &App) -> Option<(Entity<TabPanel>, Entity<OutlinePane>)> {
        self.live(cx).into_iter().find_map(|p| match &p.read(cx).content {
            TabContent::Outline(o) => Some((p.clone(), o.clone())),
            _ => None,
        })
    }

    /// The open outline pane, if any.
    pub fn outline_pane(&self, cx: &App) -> Option<Entity<OutlinePane>> {
        self.outline_panel(cx).map(|(_, o)| o)
    }

    /// The file view focused last (the focused one when it is a file's).
    fn recent_file_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        let live = self.live(cx);
        let file = |p: &&Entity<TabPanel>| p.read(cx).editor().is_some();
        self.focused_panel(cx)
            .filter(|p| file(&p))
            .or_else(|| self.focus_order.iter().rev().find_map(|id| live.iter().find(|p| p.entity_id() == *id).filter(file)).cloned())
            .or_else(|| live.iter().find(file).cloned())
    }

    /// The focused tab, but never the outline: with it focused, the file view it follows.
    pub(crate) fn file_side_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        let cur = self.focused_panel(cx)?;
        match cur.read(cx).content {
            TabContent::Outline(_) => self.recent_file_panel(cx).or(Some(cur)),
            _ => Some(cur),
        }
    }

    /// Points the outline pane at the file view focused last.
    pub(crate) fn sync_outline(&mut self, cx: &mut Context<Self>) {
        let Some(outline) = self.outline_pane(cx) else { return };
        let view = self.recent_file_panel(cx).and_then(|p| p.read(cx).editor().cloned());
        outline.update(cx, |o, cx| o.follow(view, cx));
    }

    /// Opens the outline pane right of the focused pane, or closes it. Focus stays on what it was on.
    pub fn toggle_outline_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((panel, _)) = self.outline_panel(cx) {
            let back = self.file_side_panel(cx).filter(|p| *p != panel);
            // Not `close_panel`: it would bring the first tab of all to the front.
            self.dock.update(cx, |d, cx| d.remove_panel(panel, window, cx));
            self.drop_panels(cx);
            self.focused = None;
            match back.or_else(|| self.panels.first().cloned()) {
                Some(p) => self.reveal_panel(&p, window, cx),
                None => self.sync_active(cx),
            }
            return;
        }
        let cur = self.focused_panel(cx);
        let node = cur.as_ref().and_then(|p| self.group_node_of(p, cx));
        let (Some(cur), Some(node), Some(_)) = (cur, node, self.recent_file_panel(cx)) else {
            return self.message("No file to outline", cx);
        };
        let ws = cx.weak_entity();
        let outline = cx.new(|cx| OutlinePane::new(ws.clone(), cx));
        let panel = cx.new(|cx| TabPanel::new(TabContent::Outline(outline), None, ws, window, cx));
        self.panels.push(panel.clone());
        let target = InsertTarget::Split { node, placement: Placement::Right, size: Some(px(OUTLINE_PANE_PX)) };
        self.add_to_dock(&panel, Some(target), window, cx);
        self.split_done(node, &panel, false, cx);
        self.reveal_panel(&cur, window, cx);
        self.sync_outline(cx);
    }

    /// Whether some pane shows the agenda.
    pub(crate) fn agenda_visible(&self, cx: &App) -> bool {
        self.pane_order(cx).iter().any(|n| self.pane_tabs(*n, cx).1.is_some_and(|p| matches!(p.read(cx).content, TabContent::Agenda(_))))
    }

    /// `agenda-pane`: the agenda tab moves into a pane of its own right of the file (the week agenda opens there
    /// when there is none) and focus stays where it was; an agenda already alone in its pane takes focus.
    pub fn agenda_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.agenda_panel(cx);
        if let Some((panel, a)) = &open {
            if self.group_node_of(panel, cx).is_some_and(|n| self.pane_tabs(n, cx).0.len() == 1) {
                self.reveal_panel(panel, window, cx);
                a.read(cx).focus.clone().focus(window, cx);
                return;
            }
        }
        // The file's pane is the one split, never the outline's.
        let cur = self.recent_file_panel(cx).or_else(|| self.file_side_panel(cx));
        let Some((cur, node)) = cur.and_then(|p| Some((p.clone(), self.group_node_of(&p, cx)?))) else {
            return self.agenda_open_week(window, cx);
        };
        let width = self.pane_bounds.borrow().get(&node.as_u64()).map(|b| b.get().size.width);
        let size = Some(width.filter(|w| *w > px(0.)).unwrap_or_else(|| window.viewport_size().width) * AGENDA_PANE_SHARE);
        let target = InsertTarget::Split { node, placement: Placement::Right, size };
        let panel = match &open {
            Some((panel, _)) => {
                let id = PanelId::from(panel.entity_id());
                self.dock.update(cx, |d, cx| d.move_panel(id, target, window, cx));
                panel.clone()
            }
            None => {
                let (panel, _) = self.new_agenda_panel(self.week_view(), window, cx);
                self.add_to_dock(&panel, Some(target), window, cx);
                panel
            }
        };
        self.split_done(node, &panel, false, cx);
        self.reveal_panel(&cur, window, cx);
        if open.is_none() {
            self.agenda_request(cx);
        }
    }

    /// A click in the outline: `ed` goes to heading `heading` and takes focus.
    pub(crate) fn outline_jump(&mut self, ed: &Entity<OrgEditor>, heading: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.live(cx).into_iter().find(|p| p.read(cx).editor() == Some(ed)) else { return };
        self.reveal_panel(&panel, window, cx);
        ed.update(cx, |e, cx| e.jump_to_heading(heading, cx));
    }

    /// Follows the layout and the focus: which editor views are in the focused pane, which panes dim, and the
    /// events for a pane that went away or took focus.
    pub(crate) fn sync_panes(&mut self, cx: &mut Context<Self>) {
        let order: Vec<u64> = self.pane_order(cx).iter().map(|n| n.as_u64()).collect();
        let focused = self.focused_panel(cx).and_then(|p| self.group_node_of(&p, cx)).map(|n| n.as_u64());
        for p in self.live(cx) {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            let active = self.group_node_of(&p, cx).map(|n| n.as_u64()) == focused;
            ed.update(cx, |e, cx| e.set_pane_active(active, cx));
        }
        let dimmed: Vec<u64> = match focused {
            Some(f) if self.settings.dim_inactive_panes => order.iter().copied().filter(|n| *n != f).collect(),
            _ => Vec::new(),
        };
        if *self.dimmed.borrow() != dimmed {
            *self.dimmed.borrow_mut() = dimmed;
            cx.refresh_windows();
        }
        if self.panes_hold {
            return;
        }
        for gone in self.panes_seen.iter().filter(|n| !order.contains(n)) {
            cx.emit(MotionEvent::PaneClosed { pane: *gone });
        }
        // The first pane takes focus from nowhere: no event. `from` is `None` when the old pane is gone.
        if let (Some(old), Some(to)) = (self.pane_focus, focused) {
            if old != to {
                cx.emit(MotionEvent::PaneFocused { from: Some(old).filter(|o| order.contains(o)), to });
            }
        }
        self.pane_focus = focused;
        self.panes_seen = order;
    }

    /// The panes under a scrim, as the dock draws them.
    pub fn dimmed_panes(&self) -> Vec<u64> {
        self.dimmed.borrow().clone()
    }

    /// The panes with a running cover effect.
    pub fn pane_covers(&self, _: &App) -> Vec<u64> {
        self.pane_motion.covered()
    }

    /// A tab on a new view of `src`'s buffer that starts as `src` is now (nothing is read); the caller puts it
    /// in the dock.
    fn new_view_panel(&mut self, src: &Entity<OrgEditor>, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Entity<TabPanel> {
        let state = src.read(cx).view_state(cx);
        let buffer = src.read(cx).buffer().clone();
        let th = theme::editor_theme(&self.palette.get(), px(self.settings.text_size), &self.settings.todo_faces);
        let ed = cx.new(|cx| {
            let mut e = OrgEditor::new_view(&buffer, state, th, cx);
            self.setup_view(&mut e, cx);
            e
        });
        let panel = self.editor_panel(&ed, path, window, cx);
        self.panels.push(panel.clone());
        panel
    }

    /// The tab of `path` the pane `node` holds: the one `view_for` names, else its first.
    fn tab_in(&self, node: NodeId, path: &Path, cx: &App) -> Option<Entity<TabPanel>> {
        let best = self.panel_for(path, cx).filter(|p| self.group_node_of(p, cx) == Some(node));
        best.or_else(|| self.pane_tabs(node, cx).0.into_iter().find(|p| p.read(cx).editor().is_some() && p.read(cx).path() == Some(path)))
    }

    /// Puts a new panel in the pane `node`, or (`split`) in a new pane right of it.
    pub(crate) fn place_in_pane(&mut self, panel: &Entity<TabPanel>, node: NodeId, split: bool, window: &mut Window, cx: &mut Context<Self>) {
        let target = if split {
            InsertTarget::Split { node, placement: Placement::Right, size: None }
        } else {
            InsertTarget::Tabs { node, ix: None, activate: true }
        };
        self.add_to_dock(panel, Some(target), window, cx);
        if split {
            self.split_done(node, panel, false, cx);
        }
    }

    /// The pane other than the one holding the tab `from` (gone or none: the focused tab): the next one in
    /// `other_pane`'s order. With one pane, that pane and `true`: split it. `None` with no pane at all.
    pub(crate) fn other_pane_of(&self, from: Option<EntityId>, cx: &App) -> Option<(NodeId, bool)> {
        let cur = self.live(cx).into_iter().find(|p| Some(p.entity_id()) == from).or_else(|| self.focused_panel(cx))?;
        let node = self.group_node_of(&cur, cx)?;
        // A file never goes into the outline's pane.
        let order = self.file_panes(Some(node), cx);
        let at = order.iter().position(|n| *n == node)?;
        Some(if order.len() > 1 { (order[(at + 1) % order.len()], false) } else { (node, true) })
    }

    /// Opens `path` (a file with a view) in the focused pane: its tab there, else a new view of its buffer.
    /// `false` when no view of it exists.
    pub(crate) fn show_here(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(src) = self.view_for(path, cx) else { return false };
        let node = self.file_side_panel(cx).and_then(|p| self.group_node_of(&p, cx));
        let panel = match node.and_then(|n| self.tab_in(n, path, cx)) {
            Some(p) => p,
            None => {
                let panel = self.new_view_panel(&src, path.to_path_buf(), window, cx);
                self.place(&panel, window, cx);
                panel
            }
        };
        self.reveal_panel(&panel, window, cx);
        true
    }

    /// Shows `path` in the other pane (split right first when there is one pane) and focuses it; `at` then lands
    /// the caret there. A file with no view is read first and goes to the other pane when it arrives.
    pub fn show_in_other_pane(&mut self, path: &Path, at: Option<JumpTo>, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root().join(path) };
        if let Some(to) = at {
            self.visit_jump(&full, &to, cx);
            self.set_jump(full.clone(), to);
        }
        let from = self.focused_panel(cx).map(|p| p.entity_id());
        let target = self.other_pane_of(from, cx);
        let shown = target.filter(|(_, split)| !split).and_then(|(node, _)| self.tab_in(node, &full, cx));
        let panel = match (shown, self.view_for(&full, cx), target) {
            (Some(p), _, _) => p,
            (None, Some(src), Some((node, split))) => {
                let panel = self.new_view_panel(&src, full.clone(), window, cx);
                self.place_in_pane(&panel, node, split, window, cx);
                panel
            }
            // No view of it (or no pane at all, where it opens as any file does).
            _ => {
                self.other_after = Some((full.clone(), from));
                return self.read_file(full, window, cx);
            }
        };
        self.reveal_panel(&panel, window, cx);
        self.take_jump(&full, window, cx);
    }
}

impl Workspace {
    /// Every split of the layout, outer before inner. A split's extent is what its children were last painted at
    /// (a split with an unpainted child is left out); the tree's sizes, where it has them all, give the shares.
    fn splits(&self, focused: Option<NodeId>, cx: &App) -> Vec<SplitSizes> {
        let mut out = Vec::new();
        let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) else { return out };
        let bounds = self.pane_bounds.borrow();
        tree.root().walk(&mut |n| {
            let PaneRef::Split { axis, children, sizes } = n.kind() else { return };
            if children.len() < 2 {
                return;
            }
            let mut holds = None;
            let painted: Vec<Option<f32>> = children
                .iter()
                .enumerate()
                .map(|(ix, child)| {
                    let mut tabs = Vec::new();
                    tab_nodes(child, &mut tabs);
                    if focused.is_some_and(|f| tabs.contains(&f)) {
                        holds = Some(ix);
                    }
                    let seen = tabs.iter().filter_map(|t| bounds.get(&t.as_u64()).map(|b| b.get()));
                    let all = seen.reduce(|a, b| a.union(&b))?;
                    Some(f32::from(if axis == Axis::Vertical { all.size.height } else { all.size.width }))
                })
                .collect();
            let Some(painted) = painted.into_iter().collect::<Option<Vec<f32>>>() else { return };
            // Shares from the tree, since a second key may come before the first one's frame; but its pixels go
            // stale when the window or sidebar changes width, so they are scaled to the painted extent.
            let stored = sizes.iter().map(|s| s.map(f32::from)).collect::<Option<Vec<f32>>>();
            let sizes = match stored.map(|t| (t.iter().sum::<f32>(), t)).filter(|(sum, _)| *sum > 0.) {
                Some((sum, t)) => {
                    let extent: f32 = painted.iter().sum();
                    t.into_iter().map(|v| v / sum * extent).collect()
                }
                None => painted,
            };
            out.push(SplitSizes { node: n.id(), axis, sizes, holds });
        });
        out
    }

    /// Moves a divider of the focused pane by one step, or makes the children of every split equal.
    pub fn resize_pane(&mut self, r: Resize, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.focused_panel(cx).and_then(|p| self.group_node_of(&p, cx));
        let splits = self.splits(focused, cx);
        let changed: Vec<(NodeId, Vec<f32>)> = if r == Resize::Balance {
            splits
                .into_iter()
                .map(|s| (s.node, vec![s.sizes.iter().sum::<f32>() / s.sizes.len() as f32; s.sizes.len()]))
                .collect()
        } else {
            let axis = if r == Resize::Taller { Axis::Vertical } else { Axis::Horizontal };
            // The last match is the innermost.
            let Some((mut s, at)) = splits.into_iter().rev().filter(|s| s.axis == axis).find_map(|s| s.holds.map(|at| (s, at))) else {
                return self.message("No pane to resize against", cx);
            };
            let beside = if at + 1 < s.sizes.len() { at + 1 } else { at - 1 };
            let step = RESIZE_STEP * s.sizes.iter().sum::<f32>();
            let room = |ix: usize| (s.sizes[ix] - MIN_PANE_PX).max(0.);
            let delta = if r == Resize::Narrower { -step.min(room(at)) } else { step.min(room(beside)) };
            s.sizes[at] += delta;
            s.sizes[beside] -= delta;
            vec![(s.node, s.sizes)]
        };
        let moved = !changed.is_empty();
        self.dock.update(cx, |d, cx| {
            for (node, sizes) in changed {
                d.set_split_sizes(node, sizes.into_iter().map(px).collect(), window, cx);
            }
        });
        if let Some(pane) = focused.filter(|_| moved) {
            cx.emit(MotionEvent::PaneResized { pane: pane.as_u64() });
        }
    }

    /// The child sizes of every split with more than one child, for tests (`None`: the dock shares it out).
    pub fn split_sizes_for_test(&self, cx: &App) -> Vec<Vec<Option<f32>>> {
        let mut out = Vec::new();
        if let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) {
            tree.root().walk(&mut |n| {
                if let PaneRef::Split { children, sizes, .. } = n.kind() {
                    if children.len() > 1 {
                        out.push(sizes.iter().map(|s| s.map(f32::from)).collect());
                    }
                }
            });
        }
        out
    }

    /// The pane tree as text, for tests:`col(..)` is stacked, `row(..)` side by side, `[..]` is a pane's tabs.
    pub fn layout_for_test(&self, cx: &App) -> String {
        fn show(w: &Workspace, node: &PaneNode, cx: &App) -> String {
            match node.kind() {
                PaneRef::Tabs { panels, .. } => {
                    let live = w.live(cx);
                    let names: Vec<String> = panels
                        .iter()
                        .filter_map(|id| live.iter().find(|p| PanelId::from(p.entity_id()) == *id))
                        .map(|p| p.read(cx).label(cx))
                        .collect();
                    format!("[{}]", names.join(" "))
                }
                PaneRef::Split { children: [only], .. } => show(w, only, cx),
                PaneRef::Split { axis, children, .. } => {
                    let tag = if axis == Axis::Vertical { "col" } else { "row" };
                    let inner: Vec<String> = children.iter().map(|c| show(w, c, cx)).collect();
                    format!("{tag}({})", inner.join(" "))
                }
            }
        }
        self.dock.read(cx).layout(DockPlacement::Center).map(|t| show(self, t.root(), cx)).unwrap_or_default()
    }
}
