//! Embark (Task 12c-2): the actions offered for a minibuffer candidate, by what its payload is.
use crate::completing::{Candidate, Payload};
use crate::workspace::{JumpTo, Workspace};
use gpui_kit::*;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub key: char,
    pub label: &'static str,
    pub id: ActionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionId {
    Open,
    OpenSplit,
    Narrow,
    Reveal,
    RevealInFileManager,
    CopyPath,
    CopyId,
    Describe,
    Run,
    CloseTab,
    Apply,
    MoveToFolder,
    IconAndColour,
}

const fn a(key: char, label: &'static str, id: ActionId) -> Action {
    Action { key, label, id }
}

/// The actions for a payload, in the order the popup lists them.
pub fn actions(p: &Payload) -> Vec<Action> {
    use ActionId::*;
    match p {
        Payload::Command(_) => vec![a('r', "Run", Run), a('h', "Describe", Describe)],
        Payload::Path(_) => vec![a('o', "Open", Open), a('s', "Open in Split", OpenSplit), a('v', "Show in Sidebar", Reveal), a('w', "Copy Path", CopyPath), a('f', crate::reveal::label(crate::reveal::current_os()), RevealInFileManager), a('m', "Move to Folder\u{2026}", MoveToFolder), a('i', "Icon and Colour\u{2026}", IconAndColour)],
        Payload::Heading { id, .. } => {
            let mut v = vec![
                a('o', "Open", Open),
                a('s', "Open in Split", OpenSplit),
                a('n', "Narrow", Narrow),
                a('v', "Show in Sidebar", Reveal),
                a('w', "Copy Path", CopyPath),
            ];
            if id.is_some() {
                v.push(a('i', "Copy ID", CopyId));
            }
            v.push(a('c', "Icon and Colour\u{2026}", IconAndColour));
            v
        }
        Payload::Line { .. } => vec![a('o', "Open", Open)],
        Payload::Tab(_) => vec![a('o', "Open", Open), a('k', "Close", CloseTab)],
        Payload::Theme(_) | Payload::Setting(_) => vec![a('a', "Apply", Apply)],
        Payload::None | Payload::Point(_) | Payload::Key(_) => Vec::new(),
    }
}

/// Runs action `act` on candidate `c`. Copying writes the clipboard, never a file.
pub fn run_action(
    act: ActionId,
    c: &Candidate,
    ws: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), String> {
    use ActionId::*;
    let na = || Err("That action does not apply here".to_string());
    match (act, &c.payload) {
        (Run, Payload::Command(id)) => ws.run_command(id, window, cx),
        (Describe, Payload::Command(id)) => {
            let cmd = en_ext::command(id).ok_or_else(|| format!("No such command: {id}"))?;
            let key = en_ext::key_label(ws.preset(), id).unwrap_or_else(|| "no key".to_string());
            ws.message(format!("{} ({key}): {}", cmd.name, cmd.description), cx);
            Ok(())
        }
        (Open, Payload::Path(p)) => {
            ws.open_file(p, window, cx);
            Ok(())
        }
        (Open, Payload::Heading { path, offset, .. }) => {
            ws.open_at(path, JumpTo::Heading(*offset), window, cx);
            Ok(())
        }
        (Open, Payload::Line { path, offset }) => {
            ws.open_at(path, JumpTo::Point(*offset), window, cx);
            Ok(())
        }
        (MoveToFolder, Payload::Path(p)) => {
            ws.prompt_move_file_of(p.clone(), window, cx);
            Ok(())
        }
        (IconAndColour, Payload::Path(p)) => {
            ws.open_style_picker_for_path(p, window, cx);
            Ok(())
        }
        (IconAndColour, Payload::Heading { path, offset, .. }) => {
            let rel = path.strip_prefix(&ws.root).unwrap_or(path);
            let r = ws
                .indexed_heading_ref(rel, *offset, cx)
                .ok_or_else(|| "The outline changed; nothing was changed".to_string())?;
            ws.open_style_picker(crate::file_style::StyleTarget::Heading(r), window, cx);
            Ok(())
        }
        (Open, Payload::Tab(ix)) => {
            ws.switch_to_tab(*ix, window, cx);
            Ok(())
        }
        (OpenSplit, Payload::Path(p) | Payload::Heading { path: p, .. }) => {
            let at = match &c.payload {
                Payload::Heading { offset, .. } => Some(JumpTo::Heading(*offset)),
                _ => None,
            };
            ws.show_in_other_pane(p, at, window, cx);
            Ok(())
        }
        (Narrow, Payload::Heading { path, offset, .. }) => {
            ws.open_heading(path, *offset, true, window, cx);
            Ok(())
        }
        (Reveal, Payload::Path(p)) => {
            ws.reveal_in_sidebar(p, None, window, cx);
            Ok(())
        }
        (Reveal, Payload::Heading { path, offset, .. }) => {
            ws.reveal_in_sidebar(path, Some(*offset), window, cx);
            Ok(())
        }
        (RevealInFileManager, Payload::Path(p)) => {
            ws.reveal_path(p, cx);
            Ok(())
        }
        (CopyPath, Payload::Path(p) | Payload::Heading { path: p, .. }) => {
            cx.write_to_clipboard(ClipboardItem::new_string(path_text(p)));
            Ok(())
        }
        (CopyId, Payload::Heading { id: Some(id), .. }) => {
            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
            Ok(())
        }
        (CloseTab, Payload::Tab(ix)) => {
            ws.activate_tab(*ix, window, cx);
            ws.close_tab(window, cx);
            Ok(())
        }
        (Apply, Payload::Theme(id)) => ws.set_theme(id, cx),
        (Apply, Payload::Setting(_)) => {
            ws.open_settings(None, window, cx);
            Ok(())
        }
        _ => na(),
    }
}

fn path_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
