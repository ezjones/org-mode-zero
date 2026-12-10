//! Keeps a `StatsCache` and the selection's counts for each tab editor that has been active, in the
//! background tabs too. All the counting rules are in `stats.rs`.
use crate::stats::{count_range, SelectionStats, StatsCache, INLINE_SELECTION_BYTES};
use crate::workspace::Workspace;
use en_editor::{EditorEvent, OrgEditor};
use gpui_kit::{AppContext as _, Context, Entity, EntityId, Subscription};
use org_core::Document;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub(crate) type Watches = HashMap<EntityId, Watch>;

pub(crate) struct Watch {
    cache: StatsCache,
    selection: SelectionStats,
    /// The text version and selection that `selection` is for.
    seen: (u64, Option<Range<usize>>),
    /// Bumped with `seen`: a background count of an older one is dropped.
    generation: u64,
    /// The copy large selections are counted from, made once per text version.
    snapshot: Option<(u64, Arc<Document>)>,
    _subs: [Subscription; 2],
}

/// Drops the watches of closed tabs and starts one (a full count) for a newly active editor.
pub(crate) fn follow(w: &mut Workspace, cx: &mut Context<Workspace>) {
    let open: Vec<EntityId> = w.panels.iter().filter_map(|p| p.read(cx).editor().map(Entity::entity_id)).collect();
    w.stats.retain(|id, _| open.contains(id));
    let Some(ed) = w.editor().cloned() else { return };
    if w.stats.contains_key(&ed.entity_id()) {
        return;
    }
    let events = cx.subscribe(&ed, |w, ed, ev: &EditorEvent, cx| {
        let EditorEvent::Reparsed { version, reparse } = ev else { return };
        let Some(watch) = w.stats.get_mut(&ed.entity_id()) else { return };
        watch.cache.note(*version, reparse);
        // Count only once the document is the one the last event describes.
        if ed.read(cx).version(cx) == *version {
            refresh(w, &ed, cx);
        }
    });
    // A reload or new TODO keywords bump the version with no `Reparsed`, and a selection moves with no
    // event at all. A notify can be handled before the edit's events, so a version behind is checked
    // again after them.
    let notes = cx.observe(&ed, |w, ed, cx| {
        let Some(watch) = w.stats.get(&ed.entity_id()) else { return };
        if watch.cache.version() == ed.read(cx).version(cx) {
            count_selection(w, &ed, cx);
        } else {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                this.update(cx, |w, cx| refresh(w, &ed, cx)).ok();
            });
        }
    });
    let e = ed.read(cx);
    let watch = Watch {
        cache: StatsCache::new(e.document(cx), e.version(cx)),
        selection: SelectionStats::None,
        seen: (e.version(cx), None),
        generation: 0,
        snapshot: None,
        _subs: [events, notes],
    };
    w.stats.insert(ed.entity_id(), watch);
    count_selection(w, &ed, cx);
}

fn refresh(w: &mut Workspace, ed: &Entity<OrgEditor>, cx: &mut Context<Workspace>) {
    let Some(watch) = w.stats.get_mut(&ed.entity_id()) else { return };
    let e = ed.read(cx);
    watch.cache.sync(e.document(cx), e.version(cx));
    cx.notify();
    count_selection(w, ed, cx);
}

fn count_selection(w: &mut Workspace, ed: &Entity<OrgEditor>, cx: &mut Context<Workspace>) {
    let id = ed.entity_id();
    let Some(watch) = w.stats.get_mut(&id) else { return };
    let e = ed.read(cx);
    let key = (e.version(cx), e.selection());
    if watch.seen == key {
        return;
    }
    watch.seen = key.clone();
    watch.generation += 1;
    let (version, selection) = key;
    match selection {
        Some(r) if r.len() > INLINE_SELECTION_BYTES => {
            let doc = match &watch.snapshot {
                Some((v, doc)) if *v == version => doc.clone(),
                _ => Arc::new(e.document(cx).clone()),
            };
            watch.snapshot = Some((version, doc.clone()));
            watch.selection = SelectionStats::Pending;
            let generation = watch.generation;
            let count = cx.background_spawn(async move { count_range(&doc, r.start, r.end) });
            cx.spawn(async move |this, cx| {
                let counts = count.await;
                this.update(cx, |w, cx| {
                    if let Some(watch) = w.stats.get_mut(&id).filter(|watch| watch.generation == generation) {
                        watch.selection = SelectionStats::Done(counts);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        selection => {
            watch.snapshot = None;
            watch.selection = selection.map_or(SelectionStats::None, |r| SelectionStats::Done(count_range(e.document(cx), r.start, r.end)));
        }
    }
    cx.notify();
}

impl Workspace {
    /// The active editor's counts.
    pub fn writing_stats(&self) -> Option<&StatsCache> {
        Some(&self.stats.get(&self.editor()?.entity_id())?.cache)
    }

    /// The counts of the active editor's selection.
    pub fn selection_stats(&self) -> SelectionStats {
        self.editor().and_then(|e| self.stats.get(&e.entity_id())).map_or(SelectionStats::None, |watch| watch.selection)
    }
}
