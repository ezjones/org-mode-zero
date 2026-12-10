//! The icon and colour picker popover: an icon grid, nine swatches and a Default button. Each click applies at
//! once through `Workspace::set_item_style` (one undo step in an open file); the popover stays until Escape or a
//! click outside.
use crate::file_style::{StyleChoice, StyleTarget};
use crate::item_style::{ICONS, SWATCHES, Swatch, resolve_color};
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::component::Icon;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

const COLS: usize = 8;

pub struct IconPicker {
    target: StyleTarget,
    choice: StyleChoice,
    ws: WeakEntity<Workspace>,
    palette: Rc<Cell<Palette>>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for IconPicker {}

impl Focusable for IconPicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl IconPicker {
    pub fn new(
        target: StyleTarget,
        choice: StyleChoice,
        ws: WeakEntity<Workspace>,
        palette: Rc<Cell<Palette>>,
        cx: &mut Context<Self>,
    ) -> Self {
        IconPicker {
            target,
            choice,
            ws,
            palette,
            focus: cx.focus_handle(),
        }
    }

    /// What the picker changes.
    pub fn target(&self) -> &StyleTarget {
        &self.target
    }

    /// The icon id and the colour text now chosen.
    pub fn choice(&self) -> &StyleChoice {
        &self.choice
    }

    /// The live choice for the target, so a pick changes only its own half.
    fn live(&self, cx: &mut Context<Self>) -> StyleChoice {
        match self.ws.upgrade() {
            Some(ws) => ws.read(cx).current_style_choice(&self.target, cx),
            None => self.choice.clone(),
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let (mut target, choice) = (self.target.clone(), self.choice.clone());
        if let Some(ws) = self.ws.upgrade() {
            if let StyleTarget::Heading(r) = &target {
                // A write changes the basis, and the outline may have moved: re-take the reference first.
                match ws.read(cx).retake_heading(r, cx) {
                    Some(n) => target = StyleTarget::Heading(n),
                    None => {
                        ws.update(cx, |w, cx| w.message("The outline changed; nothing was changed", cx));
                        return;
                    }
                }
                self.target = target.clone();
            }
            ws.update(cx, |w, cx| w.set_item_style(target, choice, cx))
                .detach();
        }
        cx.notify();
    }

    /// Sets the icon, keeping the colour.
    pub fn pick_icon(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.choice = self.live(cx);
        self.choice.icon = Some(id.to_string());
        self.apply(cx);
    }

    /// Sets the colour, keeping the icon. A hex colour set by hand is replaced.
    pub fn pick_swatch(&mut self, s: Swatch, cx: &mut Context<Self>) {
        self.choice = self.live(cx);
        self.choice.color = Some(s.name().to_string());
        self.apply(cx);
    }

    /// Removes both.
    pub fn pick_default(&mut self, cx: &mut Context<Self>) {
        self.choice = StyleChoice {
            icon: None,
            color: None,
        };
        self.apply(cx);
    }
}

impl Render for IconPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette.get();
        let cur_icon = self.choice.icon.as_deref().map(str::trim);
        let cur_color = self
            .choice
            .color
            .as_deref()
            .and_then(crate::item_style::parse_color);
        let tint = cur_color.map(|c| resolve_color(c, &p)).unwrap_or(p.fg);
        let mut grid = div().flex().flex_col().gap_1();
        for row in ICONS.chunks(COLS) {
            let mut r = div().flex().gap_1();
            for def in row {
                let on = cur_icon == Some(def.id);
                let id = def.id;
                r = r.child(
                    div()
                        .debug_selector(move || format!("icon-pick-{id}"))
                        .id(SharedString::from(format!("icon-pick-{id}")))
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .border_1()
                        .border_color(if on {
                            p.accent
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .bg(if on {
                            p.accent.opacity(0.15)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(move |s| s.bg(p.border))
                        .on_click(cx.listener(move |t, _, _, cx| t.pick_icon(id, cx)))
                        .child(Icon::new(def.icon).size(px(16.)).text_color(if on {
                            tint
                        } else {
                            p.fg
                        })),
                );
            }
            grid = grid.child(r);
        }
        let mut sw = div().flex().gap_1();
        for (i, s) in SWATCHES.iter().enumerate() {
            let on = cur_color == Some(crate::item_style::ItemColor::Swatch(*s));
            let (s, name) = (*s, s.name());
            sw = sw.child(
                div()
                    .debug_selector(move || format!("swatch-{name}"))
                    .id(SharedString::from(format!("swatch-{name}")))
                    .size(px(20.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(p.swatches[i])
                    .border_2()
                    .border_color(if on {
                        p.fg
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .on_click(cx.listener(move |t, _, _, cx| t.pick_swatch(s, cx))),
            );
        }
        let default = div()
            .debug_selector(|| "style-default".to_string())
            .id("style-default")
            .px_2()
            .py_1()
            .rounded(px(4.))
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(p.fg)
            .border_1()
            .border_color(p.border)
            .hover(move |s| s.bg(p.border))
            .on_click(cx.listener(|t, _, _, cx| t.pick_default(cx)))
            .child("Default");
        let focus = self.focus.clone();
        let _ = window;
        div()
            .debug_selector(|| "icon-picker".to_string())
            .track_focus(&focus)
            .key_context("IconPicker")
            .occlude()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(6.))
            .shadow_md()
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    cx.emit(DismissEvent);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(grid)
            .child(sw)
            .child(div().flex().child(default))
    }
}
