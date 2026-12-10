//! Plan 8, Task 9: paint-only motion for the bars above and below the editor and for the echo
//! toast. A bar is in the layout at full size (and clickable) from the event; only its painting is
//! clipped and faded in. A dismissed bar leaves a ghost of its own label strings, with nothing to
//! click, that takes no layout space. Nothing here is read by any logic.
//!
//! The bars are derived state, set from many places, so one diff at the top of the workspace's
//! render finds what appeared, changed or went.
use crate::motion::fx::clipped;
use crate::motion::tokens::{EASE_OUT, FAST, MID, REDUCED_FADE, TOAST_RISE_PX};
use crate::motion::{Level, Motion};
use crate::saving::Pause;
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::*;
use org_store::OnDisk;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Conflict,
    Deleted,
    Locked,
    Lossy,
    Find,
    Toast,
}

/// A bar effect in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarFx {
    pub kind: BarKind,
    /// The painted ghost of a bar already gone.
    pub leaving: bool,
    pub serial: u64,
}

/// The places a bar shows; each holds at most one effect, so a new one replaces the old.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Slot {
    Lossy,
    File,
    Find,
    Toast,
}

const SLOTS: [Slot; 4] = [Slot::Lossy, Slot::File, Slot::Find, Slot::Toast];

/// A bar's own label strings: all a ghost is drawn from.
#[derive(Clone, Default)]
struct Look {
    text: SharedString,
    /// Button labels (the file bar) or the count (the find bar).
    extra: Vec<SharedString>,
}

/// The bar a slot showed at the last render.
struct Seen {
    kind: BarKind,
    /// Tells one bar of a kind from the next (a newer conflict, another message).
    id: String,
    path: Option<PathBuf>,
    look: Look,
}

struct Live {
    fx: BarFx,
    since: Instant,
    ms: u64,
    /// The level when it started: reduced motion only fades, linearly.
    full: bool,
    look: Look,
    /// Holds the running token until the end; replacing the effect drops both.
    _end: Task<()>,
}

impl Live {
    fn progress(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.since).as_secs_f32() / Duration::from_millis(self.ms).as_secs_f32();
        let t = t.min(1.0);
        if self.full {
            EASE_OUT.eval(t)
        } else {
            t
        }
    }
}

#[derive(Default)]
struct SlotState {
    seen: Option<Seen>,
    live: Option<Live>,
}

#[derive(Default)]
pub(crate) struct BarMotion {
    slots: [SlotState; 4],
    serial: u64,
}

impl Workspace {
    pub fn bar_effects(&self) -> Vec<BarFx> {
        self.bar_motion.slots.iter().filter_map(|s| s.live.as_ref().map(|l| l.fx)).collect()
    }

    fn bar_now(&self, slot: Slot, path: &Option<PathBuf>, cx: &App) -> Option<Seen> {
        let seen = |kind, id: String, text: SharedString, extra| Some(Seen { kind, id, path: path.clone(), look: Look { text, extra } });
        match slot {
            Slot::Lossy => {
                let text = self.lossy_bar()?.to_string();
                seen(BarKind::Lossy, text.clone(), text.into(), Vec::new())
            }
            Slot::File => {
                let bar = self.file_bar(cx)?;
                let (kind, id) = match self.file_state(path.as_ref()?)?.pause.as_ref()? {
                    Pause::Locked => (BarKind::Locked, bar.text.clone()),
                    Pause::Conflict(OnDisk::Changed(l)) => (BarKind::Conflict, format!("{:?}", l.disk)),
                    _ => (BarKind::Deleted, String::new()),
                };
                seen(kind, id, bar.text.into(), bar.actions.iter().map(|a| a.label.into()).collect())
            }
            Slot::Find => {
                let bar = self.find_bar()?;
                let b = bar.read(cx);
                seen(BarKind::Find, bar.entity_id().to_string(), b.label().into(), vec![b.count_text().into()])
            }
            Slot::Toast => {
                let text = self.echo.clone()?;
                Some(Seen { kind: BarKind::Toast, id: self.echo_serial.to_string(), path: None, look: Look { text, extra: Vec::new() } })
            }
        }
    }

    /// Compares what each slot shows with the last render and starts or drops its effect; asks for
    /// the next frame while any runs.
    pub(crate) fn bar_motion_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.active_path(cx);
        for slot in SLOTS {
            let i = slot as usize;
            // The minibuffer takes the echo area over: nothing of the toast is left to draw.
            if matches!(slot, Slot::Toast) && self.minibuffer().is_some() {
                self.bar_motion.slots[i] = SlotState::default();
                continue;
            }
            let now = self.bar_now(slot, &path, cx);
            let was = self.bar_motion.slots[i].seen.take();
            match (&was, &now) {
                (Some(a), Some(b)) if a.kind == b.kind && a.id == b.id && a.path == b.path => {}
                (_, Some(b)) => self.bar_motion.slots[i].live = self.bar_start(slot, b.kind, false, Look::default(), cx),
                (Some(a), None) => {
                    // Dismissed or resolved where it was; after a tab switch there is nothing to leave.
                    let stayed = matches!(slot, Slot::Toast) || a.path == path;
                    self.bar_motion.slots[i].live = if stayed { self.bar_start(slot, a.kind, true, a.look.clone(), cx) } else { None };
                }
                (None, None) => {}
            }
            self.bar_motion.slots[i].seen = now;
        }
        if self.bar_motion.slots.iter().any(|s| s.live.is_some()) {
            window.request_animation_frame();
        }
    }

    fn bar_start(&mut self, slot: Slot, kind: BarKind, leaving: bool, look: Look, cx: &mut Context<Self>) -> Option<Live> {
        // The old effect goes first, so a replacement never holds two tokens.
        self.bar_motion.slots[slot as usize].live = None;
        let level = Motion::level(cx);
        let ms = match level {
            Level::Off => return None,
            Level::Reduced => REDUCED_FADE,
            Level::Full if leaving => FAST,
            Level::Full => MID,
        };
        let token = Motion::try_begin(cx)?;
        self.bar_motion.serial += 1;
        let serial = self.bar_motion.serial;
        let end = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            drop(token);
            this.update(cx, |w, cx| {
                let live = &mut w.bar_motion.slots[slot as usize].live;
                if live.as_ref().is_some_and(|l| l.fx.serial == serial) {
                    *live = None;
                    cx.notify();
                }
            })
            .ok();
        });
        let fx = BarFx { kind, leaving, serial };
        Some(Live { fx, since: cx.background_executor().now(), ms, full: level == Level::Full, look, _end: end })
    }

    /// The live bar as painted now: entering, it is revealed from the top and fades in.
    pub(crate) fn bar_entering(&self, slot: Slot, bar: impl IntoElement, cx: &App) -> AnyElement {
        match &self.bar_motion.slots[slot as usize].live {
            Some(l) if !l.fx.leaving => {
                let d = l.progress(cx.background_executor().now());
                let faded = div().w_full().flex_none().opacity(d).child(bar).into_any_element();
                if l.full {
                    clipped(d, faded)
                } else {
                    faded
                }
            }
            _ => bar.into_any_element(),
        }
    }

    /// The ghost of a dismissed bar, over the editor from the line where the bar was.
    pub(crate) fn bar_ghost(&self, slot: Slot, p: Palette, cx: &App) -> Option<AnyElement> {
        let l = self.bar_motion.slots[slot as usize].live.as_ref().filter(|l| l.fx.leaving)?;
        let left = 1.0 - l.progress(cx.background_executor().now());
        let Look { text, extra } = l.look.clone();
        let (bar, below) = match slot {
            Slot::Find => (crate::find_bar::ghost_el(text, extra, p), false),
            _ => (crate::file_bar::ghost_el(text, extra, p), true),
        };
        let faded = div().debug_selector(|| "bar-ghost".to_string()).w_full().opacity(left).child(bar).into_any_element();
        let painted = if l.full { clipped(left, faded) } else { faded };
        let at = div().absolute().left_0().w_full().child(painted);
        let at = if below { at.top_0() } else { at.bottom_0() };
        Some(div().relative().w_full().h(px(0.)).flex_none().child(deferred(at)).into_any_element())
    }

    /// What the echo area holds: the message rising in, or the last one fading out.
    pub(crate) fn toast(&self, cx: &App) -> Option<AnyElement> {
        let live = self.bar_motion.slots[Slot::Toast as usize].live.as_ref();
        let d = live.map(|l| l.progress(cx.background_executor().now()));
        if let Some(text) = self.echo.clone() {
            return Some(match (live, d) {
                (Some(l), Some(d)) if !l.fx.leaving => {
                    let rise = if l.full { TOAST_RISE_PX * (1.0 - d) } else { 0.0 };
                    div().relative().top(px(rise)).opacity(d).child(text).into_any_element()
                }
                _ => text.into_any_element(),
            });
        }
        let l = live.filter(|l| l.fx.leaving)?;
        Some(div().debug_selector(|| "toast-ghost".to_string()).opacity(1.0 - d?).child(l.look.text.clone()).into_any_element())
    }
}
