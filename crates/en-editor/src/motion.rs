//! Plan 8's motion events, defined once (pure, std only). `OrgEditor` emits them from `apply_op`;
//! plan 8's `en-app/src/motion/events.rs` re-exports this type. Variant list owned by plan 8.
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionEvent {
    /// Plan 6: the toggled box's `[`, after the splice is applied.
    CheckboxToggled { file: PathBuf, offset: usize, checked: bool },
    /// Plan 6: a tick or TODO change made a parent's children all done.
    ListFinished { file: PathBuf, offset: usize, from_user: bool },
    /// Plan 6 (plan 4's TODO path via `apply_op`).
    TodoChanged { file: PathBuf, offset: usize, from: Option<String>, to: Option<String> },
    /// Plan 6: byte offsets of the first and last changed line starts.
    TableRealigned { file: PathBuf, first_row: usize, last_row: usize },
    /// Plan 7.
    CaptureOpened,
    /// Plan 7.
    CaptureFiled { file: PathBuf, heading_offset: Option<usize> },
    /// Plan 7.
    CaptureAborted,
    /// Plan 7.
    AgendaViewChanged { from: String, to: String },
    /// Plan 5 refile/move.
    HeadingMoved { file: PathBuf, from: usize, to: usize },
    /// Plan 10: a pane was split off `pane` (below it, else right of it). Panes are dock node ids.
    PaneSplit { pane: u64, new_pane: u64, below: bool },
    /// Plan 10.
    PaneClosed { pane: u64 },
    /// Plan 10: a divider of `pane` (the focused one) moved.
    PaneResized { pane: u64 },
    /// Plan 10: another pane took focus.
    PaneFocused { from: Option<u64>, to: u64 },
}

impl MotionEvent {
    /// The offset in the edited file this event names, if any (the narrow filter's key).
    pub fn offset(&self) -> Option<usize> {
        match self {
            MotionEvent::CheckboxToggled { offset, .. }
            | MotionEvent::ListFinished { offset, .. }
            | MotionEvent::TodoChanged { offset, .. } => Some(*offset),
            MotionEvent::TableRealigned { first_row, .. } => Some(*first_row),
            _ => None,
        }
    }
}
