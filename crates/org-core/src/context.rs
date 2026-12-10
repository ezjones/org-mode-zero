//! Which kind of line a command acts on.
use crate::document::Document;
use crate::list::{item_of_line, line_index, scan_entry};
use crate::outline::heading_index_at;
use crate::scan::bom_len;

/// The line's kind only. `ListItem(i)` is the item's index in `list_of(doc, offset)`; a timestamp
/// under the caret is a separate query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineContext {
    Heading(usize),
    ListItem(usize),
    TableRow,
    Text,
}

/// The kind of the line holding `offset`. Local: scans only the entry around the caret.
pub fn context_at(doc: &Document, offset: usize) -> LineContext {
    let text = &doc.text;
    let offset = offset.min(text.len()).max(bom_len(text));
    if let Some(i) = heading_index_at(&doc.outline, offset) {
        let h = &doc.outline.headlines[i];
        if offset < h.next_line || (h.next_line == text.len() && !text.ends_with('\n')) {
            return LineContext::Heading(i);
        }
    }
    let Some(scan) = scan_entry(doc, offset) else { return LineContext::Text };
    let Some(li) = line_index(doc, &scan, offset) else { return LineContext::Text };
    let l = &scan.lines[li];
    if l.blank || l.opaque || l.comment {
        return LineContext::Text;
    }
    if l.table {
        return LineContext::TableRow;
    }
    match item_of_line(&scan, li) {
        Some((_, ii)) => LineContext::ListItem(ii),
        None => LineContext::Text,
    }
}
