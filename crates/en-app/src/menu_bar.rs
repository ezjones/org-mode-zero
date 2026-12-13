//! Menu rows and the Alt-tap state machine (Task 7a), the drawn bar and the popups (Task 7b).
use crate::theme::Palette;
use crate::workspace::Workspace;
use crate::{doom, title_bar};
use en_ext::Menu;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const MENUS: [(Menu, &str); 5] =
    [(Menu::File, "File"), (Menu::Edit, "Edit"), (Menu::View, "View"), (Menu::Go, "Go"), (Menu::Help, "Help")];

/// The menu titles: five text buttons in a row, each occluding. `popup` is drawn under the open
/// menu's button. Clicking runs `open_menu`. The row has no background; it sits in the top bar
/// (or, in zen, in `strip`).
pub fn bar(open: Option<Menu>, popup: Option<Entity<PopupMenu>>, p: Palette, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let mut bar = div()
        .id("menu-bar")
        .debug_selector(|| "menu-bar".to_string())
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .px_2()
        .gap_1()
        .text_size(px(13.));
    for (m, label) in MENUS {
        let on = open == Some(m);
        let (fg, hover) = (p.fg, p.border);
        let mut btn = div()
            .id(SharedString::from(format!("menu-btn-{label}")))
            .debug_selector(move || format!("menu-{label}"))
            .occlude()
            .relative()
            .h_full()
            .flex()
            .items_center()
            .px_2()
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(if on { p.fg } else { p.muted })
            .when(on, |d| d.bg(p.border))
            .hover(move |s| s.bg(hover).text_color(fg))
            .on_click(cx.listener(move |w, _, window, cx| {
                let next = if w.opened_menu() == Some(m) { None } else { Some(m) };
                w.open_menu(next, window, cx);
            }))
            .on_hover(cx.listener(move |w, hovered: &bool, window, cx| {
                if *hovered && w.opened_menu().is_some() && w.opened_menu() != Some(m) {
                    w.open_menu(Some(m), window, cx);
                }
            }))
            .child(label);
        if on {
            if let Some(popup) = popup.clone() {
                // `absolute().top_full()` puts the popup's origin at the button's bottom-left.
                btn = btn.child(
                    div().absolute().top_full().left_0().child(deferred(
                        anchored()
                            .anchor(Anchor::TopLeft)
                            .snap_to_window_with_margin(px(8.))
                            .child(div().debug_selector(|| "menu-popup".to_string()).occlude().mt_1().child(popup)),
                    )),
                );
            }
        }
        bar = bar.child(btn);
    }
    bar
}

/// Zen's F10 overlay: the menu titles on a bar-high strip of their own.
pub fn strip(menus: Stateful<Div>, p: Palette) -> Div {
    div().h(px(title_bar::HEIGHT)).w_full().bg(p.bg_alt).border_b_1().border_color(p.border).child(menus)
}

fn row_item(r: &MenuRow, p: Palette, ws: WeakEntity<Workspace>) -> PopupMenuItem {
    let (label, key, enabled) = (r.label.clone(), r.key.clone(), r.enabled);
    let id = r.command;
    let (fg, muted) = (p.fg, p.muted);
    PopupMenuItem::element(move |_, _| {
        div()
            .debug_selector({
                let l = label.clone();
                move || format!("menu-item-{l}")
            })
            .w_full()
            .flex()
            .justify_between()
            .gap_6()
            .text_color(if enabled { fg } else { muted })
            .child(label.clone())
            .children(key.clone().map(|k| div().text_color(muted).child(k)))
    })
    .checked(r.checked)
    .disabled(!r.enabled)
    .on_click(move |_, window, cx| {
        if let Some(ws) = ws.upgrade() {
            window.defer(cx, move |window, cx| {
                ws.update(cx, |w, cx| {
                    w.open_menu(None, window, cx);
                    w.abort_minibuffers(window, cx);
                    let _ = w.run_command(id, window, cx);
                });
            });
        }
    })
}

/// The popup for `menu`: the rows, and for View a `Theme` submenu ("System" then the doom themes).
pub fn build_popup(
    menu: Menu,
    rows: Vec<MenuRow>,
    theme: String,
    p: Palette,
    ws: WeakEntity<Workspace>,
    context: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    PopupMenu::build(window, cx, move |mut m, window, cx| {
        m = m.action_context(context).min_w(px(260.));
        for r in &rows {
            if r.separator_before {
                m = m.separator();
            }
            m = m.item(row_item(r, p, ws.clone()));
        }
        if menu == Menu::View {
            m = m.separator().submenu("Theme", window, cx, move |mut sub, _, _| {
                let mut choices: Vec<(String, String)> = vec![("system".into(), "System".into())];
                choices.extend(doom::themes().iter().map(|t| (t.id.to_string(), t.display_name())));
                for (id, label) in choices {
                    let (ws, checked, fg) = (ws.clone(), theme == id, p.fg);
                    sub = sub.item(
                        PopupMenuItem::element(move |_, _| {
                            let l = label.clone();
                            div().debug_selector(move || format!("menu-item-{l}")).text_color(fg).child(label.clone())
                        })
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            if let Some(ws) = ws.upgrade() {
                                ws.update(cx, |w, cx| {
                                    let _ = w.set_theme(&id, cx);
                                });
                            }
                        }),
                    );
                }
                sub
            });
        }
        m
    })
}

/// One row of a menu, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuRow {
    pub label: String,
    pub key: Option<String>,
    pub enabled: bool,
    pub checked: bool,
    pub separator_before: bool,
    pub command: &'static str,
}

/// Tells a lone Alt tap (press and release with nothing between) from Alt used as a modifier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AltTap {
    down: bool,
    tainted: bool,
}

impl AltTap {
    /// Feed every modifier change. True when a lone Alt was just released.
    pub fn modifiers(&mut self, alt: bool, others: bool) -> bool {
        if alt {
            if !self.down {
                self.down = true;
                self.tainted = others;
            } else if others {
                self.tainted = true;
            }
            return false;
        }
        let tap = self.down && !self.tainted;
        self.down = false;
        self.tainted = false;
        tap
    }

    /// Feed every keystroke: an Alt press followed by a key is not a tap.
    pub fn key(&mut self) {
        if self.down {
            self.tainted = true;
        }
    }
}
