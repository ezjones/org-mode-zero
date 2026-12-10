#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpError {
    AlreadyTopLevel,
    NoSibling,
    NotOnHeading,
    InvalidTarget,
    NoTodoKeywords,
    InvalidTodoSpec,
    IntoOwnSubtree,
    NotInList,
    NotInTable,
    NoPreviousField,
    NotOnTimestamp,
    NoSuchPriority { highest: char, lowest: char },
    NoPriority,
    BadDate,
    NotAtItem,
    IndentFirstItem,
    IndentFirstOfList,
    OutdentTop,
    OutdentMargin,
    OutdentNeedsChildren,
    CannotMoveUp,
    CannotMoveDown,
    NothingUseful,
    CheckboxUnchecked,
    CheckboxAllChecked,
    NotInDataField,
    NoDataRow,
    CannotMoveRow,
    CannotMoveColumnLeft,
    CannotMoveColumnRight,
    BadTableSize,
    NothingToConvert,
    /// A repeater counted in hours on a stamp with no time of day (Org's `user-error`).
    RepeatNeedsHour { hours: u32 },
    BadPropertyKey,
    MultilineValue,
    NoSuchProperty,
}

impl OpError {
    /// [`message`](Self::message) with the values Org puts in its text (`Cannot repeat in 4 hour(s) ...`).
    pub fn text(self) -> String {
        match self {
            OpError::RepeatNeedsHour { hours } => format!("Cannot repeat in {hours} hour(s) because no hour has been set"),
            e => e.message().to_string(),
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            OpError::AlreadyTopLevel => "Already at the top level",
            OpError::NoSibling => "Cannot move past superior level or boundary",
            OpError::NotOnHeading => "Not on a heading",
            OpError::InvalidTarget => "Invalid target",
            OpError::NoTodoKeywords => "No TODO keywords configured",
            OpError::InvalidTodoSpec => "Invalid TODO keywords",
            OpError::IntoOwnSubtree => "Cannot refile to position inside the tree or region",
            OpError::NotInList => "Not on a list item",
            OpError::NotInTable => "Not in a table",
            OpError::NoPreviousField => "Cannot move to previous table field",
            OpError::NotOnTimestamp => "Not on a timestamp",
            OpError::NoSuchPriority { .. } => "Priority out of range",
            OpError::NoPriority => "No priority cookie found in line",
            OpError::BadDate => "Bad date",
            OpError::NotAtItem => "Not at an item",
            OpError::IndentFirstItem => {
                "At first item: use S-M-<left/right> to move the whole list"
            }
            OpError::IndentFirstOfList => "Cannot indent the first item of a list",
            OpError::OutdentTop => "Cannot outdent top-level items",
            OpError::OutdentMargin => "Cannot outdent beyond margin",
            OpError::OutdentNeedsChildren => "Cannot outdent an item without its children",
            OpError::CannotMoveUp => "Cannot move this item further up",
            OpError::CannotMoveDown => "Cannot move this item further down",
            OpError::NothingUseful => "`C-c C-c' can do nothing useful here",
            OpError::CheckboxUnchecked => "Cannot toggle this checkbox: unchecked subitems",
            OpError::CheckboxAllChecked => "Cannot toggle this checkbox: all subitems checked",
            OpError::NotInDataField => "Not in table data field",
            OpError::NoDataRow => "Cannot find data row for column operation",
            OpError::CannotMoveRow => "Cannot move row further",
            OpError::CannotMoveColumnLeft => "Cannot move column further left",
            OpError::CannotMoveColumnRight => "Cannot move column further right",
            OpError::BadTableSize => "Table size must be COLUMNSxROWS, both at least 1",
            OpError::NothingToConvert => "Nothing to convert",
            OpError::BadPropertyKey => "Invalid property name",
            OpError::MultilineValue => "Property values cannot span lines",
            OpError::NoSuchProperty => "No such property",
            OpError::RepeatNeedsHour { .. } => "Cannot repeat in hours because no hour has been set",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpResult {
    pub splices: Vec<Splice>,
    pub caret: usize,
}

/// Apply splices to `text`, sorted by `(from, to)`. A zero-width insert at a removal's start is
/// legal; any real overlap panics.
pub fn apply_splices(text: &str, splices: &[Splice]) -> String {
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|s| (s.from, s.to));
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for s in sorted {
        assert!(s.from <= s.to && s.to <= text.len(), "splice out of range");
        assert!(s.from >= pos, "overlapping splices");
        out.push_str(&text[pos..s.from]);
        out.push_str(&s.insert);
        pos = s.to;
    }
    out.push_str(&text[pos..]);
    out
}

/// Where offset `p` of the old text lands after `splices` (same sort rules as `apply_splices`).
/// An offset inside a removed range lands at that splice's start, plus its insert length when the
/// offset is at the removed range's end; an insert at `p` pushes `p` after it.
pub fn map_offset(splices: &[Splice], p: usize) -> usize {
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|s| (s.from, s.to));
    let mut delta: isize = 0;
    for s in sorted {
        if s.to <= p {
            delta += s.insert.len() as isize - (s.to - s.from) as isize;
        } else if s.from < p {
            return (s.from as isize + delta) as usize;
        } else {
            break;
        }
    }
    (p as isize + delta) as usize
}
