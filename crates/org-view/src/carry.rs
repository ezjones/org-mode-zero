//! Carrying fold state and the point across a reload, by outline path.
use crate::fold::{InitialFold, Local, Remembered, View};
use crate::lines::Lines;
use org_core::{heading_index_at, outline_path, Document};
use std::collections::HashMap;

/// Fold state for `new`: each headline takes the local of the first old headline with the same
/// outline path; an unknown path is `Folded`. Drawers close.
pub fn carry_folds(old: &Document, old_view: &View, new: &Document, _new_lines: &Lines) -> InitialFold {
    let old_locals = old_view.remember().locals;
    let mut by_path: HashMap<Vec<&str>, Local> = HashMap::new();
    for (i, l) in old_locals.iter().enumerate().take(old.outline.headlines.len()) {
        by_path.entry(outline_path(&old.outline, &old.text, i)).or_insert(*l);
    }
    let locals = (0..new.outline.headlines.len())
        .map(|i| by_path.get(&outline_path(&new.outline, &new.text, i)).copied().unwrap_or(Local::Folded))
        .collect();
    InitialFold::Remembered(Remembered { locals, open_drawers: Vec::new() })
}

/// The point in `new`: the same offset into the heading with the same outline path as the one
/// owning `point` in `old`, clamped to that subtree; else `point` clamped to the text. Always on
/// a char boundary.
pub fn carry_point(old: &Document, point: usize, new: &Document) -> usize {
    let mut at = point.min(new.text.len());
    let mut end = new.text.len();
    if let Some(oi) = heading_index_at(&old.outline, point.min(old.text.len())) {
        let off = point - old.outline.headlines[oi].line_start.min(point);
        let path = outline_path(&old.outline, &old.text, oi);
        let found = (0..new.outline.headlines.len()).find(|&i| outline_path(&new.outline, &new.text, i) == path);
        if let Some(ni) = found {
            let h = &new.outline.headlines[ni];
            at = h.line_start + off;
            end = h.subtree_end;
        }
    }
    let mut at = at.min(end);
    while !new.text.is_char_boundary(at) {
        at -= 1;
    }
    at
}
