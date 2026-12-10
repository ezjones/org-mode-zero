//! The edit pipeline: one door for every change to the text (plan 4, Task 8a).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    DeleteBack,
    DeleteForward,
    Kill,
    Yank,
    Compose,
    Op,
    /// A subtree arriving from another file: never merges; undoing it keeps the text on the kill ring.
    Arrival,
    Undo,
    Redo,
}
