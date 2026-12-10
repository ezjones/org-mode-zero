//! What an editor is for: a file's tab, or the capture panel's scratch buffer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Normal,
    Capture,
}
