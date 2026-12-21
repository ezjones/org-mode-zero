//! Interactive tag (`org-set-tags`) and property (`org-set-property`, `org-delete-property`) editing.
//! All mutations flow through `org-core` ops and `OrgEditor::apply_op` (single undo step, narrowed-range safe);
//! nothing here writes to disk.
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::workspace::Workspace;
use en_editor::OrgEditor;
use en_search::sort::SortMode;
use gpui_kit::*;
use org_core::{
    document_property_keys, heading_index_at, heading_properties, is_valid_property_name, is_valid_property_value,
    is_valid_tag, parse_tags_input, remove_property, set_property, set_tags, Document, OpError, OpResult,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

pub const TAGS_HISTORY: &str = "org-tags";
pub const PROP_NAME_HISTORY: &str = "org-property-name";
pub const PROP_VALUE_HISTORY: &str = "org-property-value";
pub const PROP_DELETE_HISTORY: &str = "org-delete-property";

const STANDARD_PROPERTIES: &[&str] = &["CUSTOM_ID", "CATEGORY", "EFFORT", "ID"];
const GONE: &str = "The outline changed; nothing was changed";
const STALE: &str = "Buffer changed while the prompt was open";
const OUTSIDE_NARROW: &str = "Cannot edit outside narrowed region";

fn still_shown(ws: &mut Workspace, editor: &WeakEntity<OrgEditor>, cx: &mut Context<Workspace>) -> Option<Entity<OrgEditor>> {
    let shown = editor.upgrade().filter(|e| ws.live_panels(cx).iter().any(|p| p.read(cx).editor() == Some(e)));
    if shown.is_none() {
        ws.message(GONE, cx);
    }
    shown
}

fn check_writable(ws: &mut Workspace, ed: &Entity<OrgEditor>, cx: &mut Context<Workspace>) -> bool {
    let (read_only, path) = ed.read_with(cx, |e, cx| (e.read_only(cx), e.path(cx).cloned()));
    if path.as_ref().is_some_and(|p| ws.files.get(p).is_some_and(|st| st.lossy)) {
        ws.message("Buffer is read-only (not UTF-8)", cx);
        return false;
    }
    if read_only {
        ws.message("Buffer is read-only", cx);
        return false;
    }
    true
}

fn target_heading(ws: &mut Workspace, cx: &mut Context<Workspace>) -> Option<(Entity<OrgEditor>, Document, u64, usize)> {
    let Some(ed) = ws.editor().cloned() else {
        ws.message("No file", cx);
        return None;
    };
    if !check_writable(ws, &ed, cx) {
        return None;
    }
    let (doc, version, point, narrowed) =
        ed.read_with(cx, |e, cx| (e.document(cx).clone(), e.version(cx), e.point(), e.view().narrowed()));
    let Some(heading) = heading_index_at(&doc.outline, point) else {
        ws.message(OpError::NotOnHeading.message(), cx);
        return None;
    };
    if let Some(range) = narrowed {
        let h = &doc.outline.headlines[heading];
        if h.line_start < range.start || h.line_start >= range.end {
            ws.message(OUTSIDE_NARROW, cx);
            return None;
        }
    }
    Some((ed, doc, version, heading))
}

fn apply_heading_op(ws: &mut Workspace, ed: &Entity<OrgEditor>, op: OpResult, cx: &mut Context<Workspace>) -> Result<bool, &'static str> {
    if op.splices.is_empty() {
        return Ok(false);
    }
    let applied = ed.update(cx, |e, cx| e.apply_op(op, Vec::new(), cx));
    if !applied {
        return Err(if ed.read(cx).read_only(cx) { "Buffer is read-only" } else { OUTSIDE_NARROW });
    }
    if let Some(path) = ed.read(cx).path(cx).cloned() {
        ws.refresh_from_buffer(&path, cx);
        ws.sync_style_from_buffer(&path, ed, cx);
    }
    cx.notify();
    Ok(true)
}

/// Collects all distinct valid tags from the folder index and the live document.
pub fn collect_known_tags(ws: &Workspace, doc: &Document) -> Vec<String> {
    let mut tags = BTreeSet::new();
    if let Some(ix) = ws.index() {
        for f in ix.files.values() {
            for t in f.filetags.iter().chain(f.headings.iter().flat_map(|h| h.tags.iter())) {
                if is_valid_tag(t) {
                    tags.insert(t.clone());
                }
            }
        }
    }
    for t in &doc.settings.filetags {
        if is_valid_tag(t) {
            tags.insert(t.clone());
        }
    }
    for h in &doc.outline.headlines {
        for t in h.tag_list(&doc.text) {
            if is_valid_tag(t) {
                tags.insert(t.to_string());
            }
        }
    }
    tags.into_iter().collect()
}

/// Builds dynamic completion sources for the tag prompt given the current input and known tags.
pub fn tag_sources(input: &str, known: &[String], had_tags: bool) -> Vec<Source> {
    let split_at = input.rfind([':', ',', ' ', '\t']).map_or(0, |i| i + 1);
    let (prefix, tail) = input.split_at(split_at);
    let used: Vec<&str> = prefix.split([':', ',', ' ', '\t']).filter(|s| !s.is_empty()).collect();
    let format_cand = |tag: &str| -> String {
        if prefix.is_empty() {
            tag.to_string()
        } else if prefix.starts_with(':') && prefix.ends_with(':') {
            format!("{prefix}{tag}:")
        } else {
            format!("{prefix}{tag}")
        }
    };
    let mut candidates = Vec::new();
    if tail.is_empty() {
        if parse_tags_input(input).is_ok() {
            let ann = if input.trim().trim_matches(':').is_empty() {
                if had_tags { "clear tags" } else { "no tags" }
            } else {
                "accept current"
            };
            candidates.push(Candidate {
                text: input.to_string(),
                annotation: Some(ann.into()),
                payload: Payload::None,
            });
        }
        for tag in known {
            if !used.iter().any(|u| *u == tag.as_str()) {
                candidates.push(Candidate { text: format_cand(tag), annotation: None, payload: Payload::None });
            }
        }
    } else {
        let mut exact = Vec::new();
        let mut pref = Vec::new();
        let mut rest = Vec::new();
        for tag in known {
            if used.iter().any(|u| *u == tag.as_str()) {
                continue;
            }
            let cand = Candidate { text: format_cand(tag), annotation: None, payload: Payload::None };
            if tag == tail {
                exact.push(cand);
            } else if tag.starts_with(tail) {
                pref.push(cand);
            } else {
                rest.push(cand);
            }
        }
        candidates.extend(exact);
        candidates.extend(pref);
        candidates.extend(rest);
    }
    vec![Source { name: "", narrow: None, candidates }]
}

/// Builds property-key completion candidates: local heading properties (with values), document keys,
/// and standard Org property keys, deduplicated case-insensitively.
pub fn property_key_candidates(doc: &Document, heading: usize) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut push = |key: String, value: Option<String>| {
        if seen.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
            return;
        }
        seen.push(key.clone());
        out.push(Candidate { text: key, annotation: value.filter(|v| !v.is_empty()), payload: Payload::None });
    };
    for (k, v) in heading_properties(doc, heading) {
        push(k, Some(v));
    }
    for k in document_property_keys(doc) {
        push(k, None);
    }
    for &k in STANDARD_PROPERTIES {
        push(k.to_string(), None);
    }
    out
}

fn validate_tags(input: &str) -> Result<Vec<String>, String> {
    parse_tags_input(input).map_err(|_| "Invalid tag".to_string())
}

impl Workspace {
    /// `org::set_tags` (`org-set-tags`): prompt for the enclosing heading's tags and apply as one undo step.
    pub fn org_set_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ed, doc, version, heading)) = target_heading(self, cx) else { return };
        let current = doc.outline.headlines[heading].tag_list(&doc.text);
        let had_tags = !current.is_empty();
        let initial = if current.is_empty() { String::new() } else { format!(":{}:", current.join(":")) };
        let known = Rc::new(collect_known_tags(self, &doc));
        let sources = tag_sources(&initial, &known, had_tags);
        let weak = ed.downgrade();
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let text = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            let tags = match validate_tags(&text) {
                Ok(t) => t,
                Err(m) => return w.message(m, cx),
            };
            let Some(ed) = still_shown(w, &weak, cx) else { return };
            if ed.read(cx).version(cx) != version {
                return w.message(STALE, cx);
            }
            if !check_writable(w, &ed, cx) {
                return;
            }
            let doc = ed.read(cx).document(cx).clone();
            let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
            let op = match set_tags(&doc, heading, &refs) {
                Ok(op) => op,
                Err(e) => return w.message(e.message(), cx),
            };
            if let Err(m) = apply_heading_op(w, &ed, op, cx) {
                return w.message(m, cx);
            }
            if tags.is_empty() {
                w.message("Tags cleared", cx);
            } else {
                w.message(format!("Tags set: :{}:", tags.join(":")), cx);
            }
        });
        let mut req = Request::new("Tags: ", TAGS_HISTORY, sources, accept);
        req.require_match = false;
        req.sort = SortMode::Keep;
        req.initial = initial.clone();
        let last = RefCell::new(initial);
        let known_refresh = known.clone();
        req.refresh = Some(Rc::new(move |text: &str| {
            if *last.borrow() == text {
                return None;
            }
            *last.borrow_mut() = text.to_string();
            Some(tag_sources(text, &known_refresh, had_tags))
        }));
        req.hint = Some(Rc::new(move |t, _| match validate_tags(t) {
            Ok(tags) if !tags.is_empty() => Some(format!(":{}:", tags.join(":"))),
            Ok(_) if had_tags => Some("clear tags".into()),
            Ok(_) => None,
            Err(e) => Some(e),
        }));
        req.validate = Some(Rc::new(|t, _| validate_tags(t).map(|_| ())));
        self.completing_read(req, window, cx);
    }

    /// `org::set_property` (`org-set-property`): prompt for property name, then value, and apply as one undo step.
    pub fn org_set_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ed, doc, version, heading)) = target_heading(self, cx) else { return };
        let candidates = property_key_candidates(&doc, heading);
        let weak = ed.downgrade();
        let accept_name = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let key = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            if !is_valid_property_name(&key) {
                return w.message(OpError::BadPropertyKey.message(), cx);
            }
            let Some(ed) = still_shown(w, &weak, cx) else { return };
            if ed.read(cx).version(cx) != version {
                return w.message(STALE, cx);
            }
            if !check_writable(w, &ed, cx) {
                return;
            }
            let doc = ed.read(cx).document(cx);
            let current_val = heading_properties(doc, heading)
                .into_iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&key))
                .map(|(_, v)| v)
                .unwrap_or_default();
            let weak2 = ed.downgrade();
            let key_for_apply = key.clone();
            let accept_val = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                let value = match a {
                    Accepted::Candidate(c) => c.text,
                    Accepted::Input(s) => s,
                };
                if !is_valid_property_value(&value) {
                    return w.message(OpError::MultilineValue.message(), cx);
                }
                let Some(ed) = still_shown(w, &weak2, cx) else { return };
                if ed.read(cx).version(cx) != version {
                    return w.message(STALE, cx);
                }
                if !check_writable(w, &ed, cx) {
                    return;
                }
                let doc = ed.read(cx).document(cx).clone();
                let op = match set_property(&doc, heading, &key_for_apply, &value) {
                    Ok(op) => op,
                    Err(e) => return w.message(e.message(), cx),
                };
                if let Err(m) = apply_heading_op(w, &ed, op, cx) {
                    return w.message(m, cx);
                }
                w.message(format!("Set {key_for_apply}"), cx);
            });
            let mut req = Request::new(&format!("{key} value: "), PROP_VALUE_HISTORY, Vec::new(), accept_val);
            req.require_match = false;
            req.initial = current_val;
            req.validate = Some(Rc::new(|t, _| {
                if is_valid_property_value(t) {
                    Ok(())
                } else {
                    Err(OpError::MultilineValue.message().to_string())
                }
            }));
            w.completing_read(req, window, cx);
        });
        let mut req = Request::new(
            "Property: ",
            PROP_NAME_HISTORY,
            vec![Source { name: "", narrow: None, candidates }],
            accept_name,
        );
        req.require_match = false;
        req.sort = SortMode::Score;
        req.hint = Some(Rc::new(|t, _| {
            if !t.is_empty() && !is_valid_property_name(t) {
                Some(OpError::BadPropertyKey.message().to_string())
            } else {
                None
            }
        }));
        req.validate = Some(Rc::new(|t, _| {
            if is_valid_property_name(t) {
                Ok(())
            } else {
                Err(OpError::BadPropertyKey.message().to_string())
            }
        }));
        self.completing_read(req, window, cx);
    }

    /// `org::delete_property` (`org-delete-property`): prompt for a local property to remove from the enclosing heading.
    pub fn org_delete_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ed, doc, version, heading)) = target_heading(self, cx) else { return };
        let props = heading_properties(&doc, heading);
        if props.is_empty() {
            self.message("No properties on heading", cx);
            return;
        }
        let candidates: Vec<Candidate> = props
            .into_iter()
            .map(|(k, v)| Candidate {
                text: k,
                annotation: (!v.is_empty()).then_some(v),
                payload: Payload::None,
            })
            .collect();
        let weak = ed.downgrade();
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let key = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            let Some(ed) = still_shown(w, &weak, cx) else { return };
            if ed.read(cx).version(cx) != version {
                return w.message(STALE, cx);
            }
            if !check_writable(w, &ed, cx) {
                return;
            }
            let doc = ed.read(cx).document(cx).clone();
            let op = match remove_property(&doc, heading, &key) {
                Ok(op) => op,
                Err(e) => return w.message(e.message(), cx),
            };
            if let Err(m) = apply_heading_op(w, &ed, op, cx) {
                return w.message(m, cx);
            }
            w.message(format!("Deleted {key}"), cx);
        });
        let mut req = Request::new(
            "Delete property: ",
            PROP_DELETE_HISTORY,
            vec![Source { name: "", narrow: None, candidates }],
            accept,
        );
        req.require_match = true;
        req.sort = SortMode::Keep;
        self.completing_read(req, window, cx);
    }
}
