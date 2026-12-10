//! Which-key hints: while a prefix key waits for its next stroke, a panel above the echo area lists the keys that
//! can follow. It never eats a chord: it only reads the window's pending input and its possible bindings.
use crate::theme::Palette;
use crate::workspace::Workspace;
use en_ext::Hint;
use gpui_kit::*;
use std::time::Duration;

/// The panel's state: `hints` is `Some` only while it shows.
#[derive(Default)]
pub struct WhichKey {
    pub hints: Option<Vec<Hint>>,
    serial: u64,
    _timer: Option<Task<()>>,
}

impl Workspace {
    /// Called whenever the window's pending input changes: hides the panel and, while a prefix waits, shows it after
    /// `which_key_delay_ms`.
    pub(crate) fn pending_input_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_showing = self.wk.hints.take().is_some();
        self.wk.serial += 1;
        self.wk._timer = None;
        if was_showing {
            cx.notify();
        }
        if !self.settings.which_key {
            return;
        }
        let Some(pending) = window.pending_input_keystrokes().map(|k| k.to_vec()) else { return };
        let serial = self.wk.serial;
        let delay = Duration::from_millis(u64::from(self.settings.which_key_delay_ms));
        self.wk._timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update_in(cx, |w, window, cx| {
                if w.wk.serial != serial || !w.settings.which_key {
                    return;
                }
                let owned: Vec<(String, String)> = window
                    .possible_bindings_for_input(&pending)
                    .iter()
                    .map(|b| {
                        let keys = b.keystrokes().iter().map(|k| k.unparse(OperatingSystem::Mac)).collect::<Vec<_>>().join(" ");
                        (keys, b.action().name().to_string())
                    })
                    .collect();
                let cands: Vec<(&str, &str)> = owned.iter().map(|(k, a)| (k.as_str(), a.as_str())).collect();
                let hints = en_ext::hints(w.settings.preset, pending.len(), &cands);
                if !hints.is_empty() {
                    w.wk.hints = Some(hints);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The which-key panel's lines, while it shows.
    pub fn which_key(&self) -> Option<&[Hint]> {
        self.wk.hints.as_deref()
    }
}

/// The panel: `<key>  <label>` in three columns, drawn above the echo area.
pub fn panel(hints: &[Hint], p: Palette) -> Div {
    let rows = hints.len().div_ceil(3);
    let cols: Vec<Div> = hints
        .chunks(rows.max(1))
        .map(|chunk| {
            div().flex_1().min_w_0().flex().flex_col().children(chunk.iter().map(|h| {
                div()
                    .flex()
                    .gap_2()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().w(px(90.)).flex_none().text_color(p.accent).child(h.key.clone()))
                    .child(div().text_color(if h.prefix { p.muted } else { p.fg }).child(h.label.clone()))
            }))
        })
        .collect();
    div()
        .debug_selector(|| "which-key".to_string())
        .w_full()
        .flex_none()
        .flex()
        .gap_3()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(p.border)
        .bg(p.bg_alt)
        .text_size(px(13.))
        .children(cols)
}
