//! Actions in namespace `editor`, named after Task 6a's command ids (`editor::cycle_local`, ...).
use gpui_kit::*;
use std::rc::Rc;

actions!(
    editor,
    [
        #[action(name = "cycle_local")]
        CycleLocal,
        #[action(name = "cycle_global")]
        CycleGlobal,
        #[action(name = "narrow_subtree")]
        NarrowSubtree,
        #[action(name = "widen")]
        Widen,
        #[action(name = "up")]
        Up,
        #[action(name = "down")]
        Down,
        #[action(name = "left")]
        Left,
        #[action(name = "right")]
        Right,
        #[action(name = "line_start")]
        LineStart,
        #[action(name = "line_end")]
        LineEnd,
        #[action(name = "page_up")]
        PageUp,
        #[action(name = "page_down")]
        PageDown,
        #[action(name = "doc_start")]
        DocStart,
        #[action(name = "doc_end")]
        DocEnd,
        #[action(name = "recenter")]
        Recenter,
        #[action(name = "newline")]
        Newline,
        #[action(name = "delete_backward")]
        DeleteBackward,
        #[action(name = "delete_forward")]
        DeleteForward,
        #[action(name = "open_line")]
        OpenLine,
        #[action(name = "kill_line")]
        KillLine,
        #[action(name = "kill_word")]
        KillWord,
        #[action(name = "backward_kill_word")]
        BackwardKillWord,
        #[action(name = "word_left")]
        WordLeft,
        #[action(name = "word_right")]
        WordRight,
        #[action(name = "set_mark")]
        SetMark,
        #[action(name = "exchange_point_and_mark")]
        ExchangePointAndMark,
        #[action(name = "keyboard_quit")]
        KeyboardQuit,
        #[action(name = "select_left")]
        SelectLeft,
        #[action(name = "select_right")]
        SelectRight,
        #[action(name = "select_up")]
        SelectUp,
        #[action(name = "select_down")]
        SelectDown,
        #[action(name = "select_line_start")]
        SelectLineStart,
        #[action(name = "select_line_end")]
        SelectLineEnd,
        #[action(name = "select_word_left")]
        SelectWordLeft,
        #[action(name = "select_word_right")]
        SelectWordRight,
        #[action(name = "select_doc_start")]
        SelectDocStart,
        #[action(name = "select_doc_end")]
        SelectDocEnd,
        #[action(name = "shift_left")]
        ShiftLeft,
        #[action(name = "shift_right")]
        ShiftRight,
        #[action(name = "shift_control_left")]
        ShiftControlLeft,
        #[action(name = "shift_control_right")]
        ShiftControlRight,
        #[action(name = "todo")]
        Todo,
        #[action(name = "edit_todo_keywords")]
        EditTodoKeywords,
        #[action(name = "undo")]
        Undo,
        #[action(name = "redo")]
        Redo,
        #[action(name = "cut")]
        Cut,
        #[action(name = "copy")]
        Copy,
        #[action(name = "paste")]
        Paste,
        #[action(name = "yank_pop")]
        YankPop,
        #[action(name = "select_all")]
        SelectAll,
        #[action(name = "find")]
        Find,
        #[action(name = "find_backward")]
        FindBackward,
        #[action(name = "promote")]
        Promote,
        #[action(name = "demote")]
        Demote,
        #[action(name = "promote_subtree")]
        PromoteSubtree,
        #[action(name = "demote_subtree")]
        DemoteSubtree,
        #[action(name = "move_subtree_up")]
        MoveSubtreeUp,
        #[action(name = "move_subtree_down")]
        MoveSubtreeDown,
        #[action(name = "insert_heading")]
        InsertHeading,
        #[action(name = "insert_heading_always")]
        InsertHeadingAlways,
        #[action(name = "insert_todo_heading")]
        InsertTodoHeading,
        #[action(name = "refile")]
        Refile,
        #[action(name = "follow_link")]
        FollowLink,
        #[action(name = "ctrl_c_ctrl_c")]
        CtrlCCtrlC,
        #[action(name = "toggle_checkbox")]
        ToggleCheckbox,
        #[action(name = "ctrl_c_minus")]
        CtrlCMinus,
        #[action(name = "timestamp")]
        Timestamp,
        #[action(name = "timestamp_inactive")]
        TimestampInactive,
        #[action(name = "schedule")]
        Schedule,
        #[action(name = "deadline")]
        Deadline,
        #[action(name = "remove_schedule")]
        RemoveSchedule,
        #[action(name = "remove_deadline")]
        RemoveDeadline,
        #[action(name = "priority")]
        OrgPriority,
        #[action(name = "shift_up")]
        ShiftUp,
        #[action(name = "shift_down")]
        ShiftDown,
        #[action(name = "table_create")]
        TableCreate,
        #[action(name = "shift_meta_up")]
        ShiftMetaUp,
        #[action(name = "shift_meta_down")]
        ShiftMetaDown,
        #[action(name = "table_hline_move")]
        TableHlineMove,
    ]
);

/// Bind the `editor::` rows of every preset by command id, with the predicate `"<tag> > <context>"`
/// (`app::` rows are bound by en-app).
pub fn bind_keys(cx: &mut App) {
    let mut out = Vec::new();
    for p in en_ext::Preset::ALL {
        for b in en_ext::bindings(p).iter().filter(|b| b.command.starts_with("editor::")) {
            let action = match cx.build_action(b.command, None) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("en-editor: no action for {}: {e}", b.command);
                    continue;
                }
            };
            let pred = format!("{} > {}", p.tag(), b.context);
            let ctx = match KeyBindingContextPredicate::parse(&pred) {
                Ok(c) => Rc::new(c),
                Err(e) => {
                    eprintln!("en-editor: bad context {pred:?}: {e}");
                    continue;
                }
            };
            match KeyBinding::load(b.keys, action, Some(ctx), false, None, cx) {
                Ok(k) => out.push(k),
                Err(e) => eprintln!("en-editor: bad keys {:?}: {e}", b.keys),
            }
        }
    }
    cx.bind_keys(out);
}
