//! Crash-safe capture drafts (plan 7, Task 11a).
//!
//! `capture-draft.json` in the app data folder holds the open capture: template id, answers, text, origin file,
//! caret and `filing`. It is written only through `AppData::write` and deleted only through `AppData::remove`:
//! 500 ms after the last edit; synchronously at `C-c C-c` before the preflight, with `filing: Some(<file>)`;
//! rewritten with `filing: None` when the filing is refused or fails; deleted once the filing is confirmed
//! or on `C-c C-k`. At startup a draft is offered back; one with `filing` set says it may already be filed.
use crate::capture::CapturePhase;
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::workspace::Workspace;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

pub const DRAFT_FILE: &str = "capture-draft.json";
/// Quiet time after the last edit before the draft is written.
pub const DRAFT_DEBOUNCE_MS: u64 = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub template: String,
    pub answers: Vec<String>,
    pub text: String,
    pub origin: Option<String>,
    pub caret: usize,
    pub filing: Option<String>,
    /// Owner marker: true for the quick window's draft, false for the `C-c c` panel's.
    #[serde(default)]
    pub quick: bool,
    /// A quick draft's `filing` target file as it was on disk right after the write (blake3, hex): a restart
    /// whose file still has this hash has already filed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filed: Option<String>,
}

impl Draft {
    /// The startup question for this draft.
    pub fn question(&self) -> String {
        match &self.filing {
            Some(f) => format!("Resume the unfinished capture? It may already be in {f}"),
            None => "Resume the unfinished capture?".to_string(),
        }
    }
}

thread_local! {
    static CRASH: Cell<bool> = const { Cell::new(false) };
    static CRASH_WRITTEN: Cell<bool> = const { Cell::new(false) };
}

/// Test seam: while set, a door write that has landed is followed by no bookkeeping at all (a crash between
/// the save and `capture_written`).
pub fn set_crash_before_written(on: bool) {
    CRASH_WRITTEN.with(|c| c.set(on));
}

pub(crate) fn crash_before_written() -> bool {
    CRASH_WRITTEN.with(|c| c.get())
}

/// Test seam: while set, the draft is not deleted once a filing is confirmed (a crash right after the write).
pub fn set_crash_before_draft_filed(on: bool) {
    CRASH.with(|c| c.set(on));
}

impl Workspace {
    /// The panel's current state as a draft.
    fn draft_now(&self, filing: Option<String>, cx: &App) -> Option<Draft> {
        let (ed, tpl) = (self.capture.editor.as_ref()?, self.capture.template.as_ref()?);
        let e = ed.read(cx);
        Some(Draft {
            template: tpl.key.clone(),
            answers: self.capture.answers.clone(),
            text: e.text(cx).to_string(),
            origin: self.active_path(cx).map(|p| p.to_string_lossy().into_owned()),
            caret: e.point(),
            filing,
            quick: false,
            filed: None,
        })
    }

    fn draft_write(&mut self, filing: Option<String>, cx: &App) {
        let Some(d) = self.draft_now(filing, cx) else { return };
        let (Some(data), Ok(json)) = (self.data.as_ref(), serde_json::to_string(&d)) else { return };
        // A failed write must not stop the capture: the panel still holds the text.
        let _ = data.write(DRAFT_FILE, &json);
    }

    /// The draft is gone: any pending debounce is void.
    pub(crate) fn draft_gone(&mut self) {
        self.capture.draft_gen += 1;
        if let Some(data) = &self.data {
            let _ = data.remove(DRAFT_FILE);
        }
    }

    /// An edit in the panel: the draft is written after 500 ms of quiet (only the latest edit's timer acts).
    pub(crate) fn draft_edited(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.capture.phase, CapturePhase::Open | CapturePhase::Refused(_)) {
            return;
        }
        self.capture.draft_gen += 1;
        let tick = self.capture.draft_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(DRAFT_DEBOUNCE_MS)).await;
            this.update(cx, |w, cx| {
                if w.capture.draft_gen == tick && matches!(w.capture.phase, CapturePhase::Open | CapturePhase::Refused(_)) {
                    w.draft_write(None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `C-c C-c`: before the preflight the draft is written synchronously with the latest text and the file.
    pub(crate) fn draft_filing(&mut self, rel: &Path, cx: &mut Context<Self>) {
        self.capture.draft_gen += 1;
        if self.quick_draft_set(Some(rel.to_string_lossy().into_owned()), false) {
            return;
        }
        self.draft_write(Some(rel.to_string_lossy().into_owned()), cx);
    }

    /// The filing was refused or failed: the draft is written back with `filing: None`.
    pub(crate) fn draft_refused(&mut self, cx: &mut Context<Self>) {
        self.capture.draft_gen += 1;
        if self.quick_draft_set(None, true) {
            return;
        }
        self.draft_write(None, cx);
    }

    /// The filing is confirmed: the draft is deleted.
    pub(crate) fn draft_filed(&mut self) {
        if CRASH.with(|c| c.get()) {
            return;
        }
        self.draft_gone();
    }

    /// Startup: a draft on disk is offered back in the minibuffer.
    pub(crate) fn draft_offer_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.data.as_ref().and_then(|d| d.read(DRAFT_FILE)).and_then(|t| serde_json::from_str::<Draft>(&t).ok()) else {
            return;
        };
        // A quick draft is the hotkey window's; it comes back there, never as a panel question.
        if d.quick {
            return;
        }
        let candidates = ["yes", "no"]
            .iter()
            .map(|t| Candidate { text: t.to_string(), annotation: None, payload: Payload::None })
            .collect();
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let text = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            match text.as_str() {
                "yes" => w.capture_draft_resume(window, cx),
                "no" => w.capture_draft_decline(cx),
                _ => {}
            }
        });
        let mut req = Request::new(&format!("{} ", d.question()), "org-capture", vec![Source { name: "", narrow: None, candidates }], accept);
        req.sort = en_search::sort::SortMode::Keep;
        req.select = Some(0);
        self.capture.offer = Some(d);
        self.completing_read(req, window, cx);
    }

    /// Rewrites the quick draft on disk with `filing` (and clears the filed hash when `clear`); false when the
    /// slot holds no quick draft (the panel's draft is written by `draft_write`).
    pub(crate) fn quick_draft_set(&mut self, filing: Option<String>, clear: bool) -> bool {
        let Some(mut d) = self.draft_on_disk().filter(|d| d.quick) else { return false };
        d.filing = filing;
        if clear {
            d.filed = None;
        }
        if let (Some(data), Ok(json)) = (self.data.as_ref(), serde_json::to_string(&d)) {
            let _ = data.write(DRAFT_FILE, &json);
        }
        true
    }

    /// The quick draft's file now holds the entry: record the hash it has (before the draft is deleted, so a
    /// crash between the two leaves the proof).
    pub(crate) fn quick_draft_filed(&mut self, hash: &[u8; 32]) {
        let Some(mut d) = self.draft_on_disk().filter(|d| d.quick && d.filing.is_some()) else { return };
        d.filed = Some(hash.iter().map(|b| format!("{b:02x}")).collect());
        if let (Some(data), Ok(json)) = (self.data.as_ref(), serde_json::to_string(&d)) {
            let _ = data.write(DRAFT_FILE, &json);
        }
    }

    /// The draft file as it is on disk (either owner's).
    pub(crate) fn draft_on_disk(&self) -> Option<Draft> {
        self.data.as_ref()?.read(DRAFT_FILE).and_then(|t| serde_json::from_str::<Draft>(&t).ok())
    }

    /// The startup question, while a draft waits for an answer.
    pub fn capture_draft_offer(&self) -> Option<String> {
        self.capture.offer.as_ref().map(Draft::question)
    }

    /// Answer yes: the panel comes back with the draft's text and caret. The draft stays until the filing.
    pub fn capture_draft_resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.capture.phase, CapturePhase::Opening | CapturePhase::Open | CapturePhase::Filing { .. } | CapturePhase::Refused(_)) {
            self.message("A capture is already open", cx);
            return;
        }
        let Some(d) = self.capture.offer.take() else { return };
        let Some(tpl) = self.settings.capture_templates.iter().find(|t| t.key == d.template).cloned() else {
            self.message(format!("No capture template \"{}\"; the draft is kept", d.template), cx);
            return;
        };
        let mut caret = d.caret.min(d.text.len());
        while !d.text.is_char_boundary(caret) {
            caret -= 1;
        }
        self.capture_panel_open(tpl, d.answers, d.text, caret, None, window, cx);
        self.capture.initial = String::new(); // a resumed draft is always worth asking about
    }

    /// Answer no: the draft is deleted.
    pub fn capture_draft_decline(&mut self, _cx: &mut Context<Self>) {
        self.capture.offer = None;
        self.draft_gone();
    }
}
