//! The `completing_read` request types (Task 12b-1).
use crate::workspace::Workspace;
use en_search::sort::SortMode;
use gpui_kit::*;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    None,
    Command(&'static str),
    Path(PathBuf),
    Heading { path: PathBuf, offset: usize, id: Option<String> },
    Tab(usize),
    Theme(&'static str),
    Setting(&'static str),
    Point(usize),
    /// A place in a file: the byte offset of a line's point of interest.
    Line { path: PathBuf, offset: usize },
    Key(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    pub annotation: Option<String>,
    pub payload: Payload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: &'static str,
    pub narrow: Option<char>,
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accepted {
    Candidate(Candidate),
    Input(String),
}

pub type Hook<A> = Rc<dyn Fn(A, &mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// A live line computed from the input (and the workspace, for the clock).
pub type HintFn = Rc<dyn Fn(&str, &Workspace) -> Option<String>>;
/// Checks an answer before the minibuffer closes; an error keeps it open.
pub type ValidateFn = Rc<dyn Fn(&str, &Workspace) -> Result<(), String>>;

pub struct Request {
    pub prompt: String,
    pub history: &'static str,
    pub sources: Vec<Source>,
    pub initial: String,
    pub sort: SortMode,
    pub require_match: bool,
    pub select: Option<usize>,
    pub refresh: Option<Rc<dyn Fn(&str) -> Option<Vec<Source>>>>,
    pub preview: Option<Hook<Option<Candidate>>>,
    pub restore: Option<Hook<()>>,
    /// Enter on a candidate that ends in `/` (a folder) puts it in the prompt instead of accepting it.
    pub dir_enter: bool,
    /// Backspace: what the whole input becomes, or `None` to let the Input delete a character.
    pub backspace: Option<Rc<dyn Fn(&str) -> Option<String>>>,
    /// A live line shown after the input (a date preview, an error).
    pub hint: Option<HintFn>,
    /// Checked on Enter for a typed answer; `Err` keeps the minibuffer open and says why.
    pub validate: Option<ValidateFn>,
    pub accept: Hook<Accepted>,
}

impl Request {
    pub fn new(prompt: &str, history: &'static str, sources: Vec<Source>, accept: Hook<Accepted>) -> Request {
        Request {
            prompt: prompt.to_string(),
            history,
            sources,
            initial: String::new(),
            sort: SortMode::History,
            require_match: true,
            select: None,
            refresh: None,
            preview: None,
            restore: None,
            dir_enter: false,
            backspace: None,
            hint: None,
            validate: None,
            accept,
        }
    }
}
