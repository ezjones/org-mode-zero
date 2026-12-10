//! `en-app --timing FILE`: opens FILE in a window, times open, first frame and three actions (each the action
//! plus the frame it causes), prints one line and exits. Writes no file.
use crate::theme;
use en_editor::actions::{CycleGlobal, Down, PageDown};
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{Defaults, Document, Startup};
use org_view::InitialFold;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Timing {
    pub open: f64,
    pub first_frame: f64,
    pub global_cycle: f64,
    pub scroll_page: f64,
    pub caret_move: f64,
    pub typing: f64,
}

pub fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

pub fn format_line(t: &Timing) -> String {
    format!(
        "open {:.1} ms, first frame {:.1} ms, global cycle {:.1} ms (median of 9), scroll page {:.1} ms (median of 20), caret move {:.1} ms (median of 20), typing {:.1} ms (median of 20)",
        t.open, t.first_frame, t.global_cycle, t.scroll_page, t.caret_move, t.typing
    )
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

/// Starts the measurement; the process exits when it is done (status 1 with a message if FILE cannot be read).
pub fn run(file: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        match measure(file, cx).await {
            Ok(t) => {
                println!("{}", format_line(&t));
                cx.update(|cx| cx.quit());
            }
            Err(e) => {
                eprintln!("en-app: {e}");
                std::process::exit(1);
            }
        }
    })
    .detach();
}

pub async fn measure(file: PathBuf, cx: &mut AsyncApp) -> Result<Timing, String> {
    let t0 = Instant::now();
    let bytes = std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    drop(bytes);
    let doc = Document::parse(text, &Defaults::default());
    let parse_ms = ms(t0);
    // Every row is shown, the heaviest start.
    let built = std::rc::Rc::new(std::cell::Cell::new(None::<(Instant, f64)>));
    let (win, ed) = cx
        .update(|cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1200.), px(800.)), cx))),
                ..Default::default()
            };
            let th = theme::editor_theme(&theme::current(cx, &crate::settings::Settings::default()), px(crate::settings::DEFAULT_TEXT_SIZE), &crate::settings::default_todo_faces());
            let built = built.clone();
            gpui_kit::open_window(options, cx, move |_, cx| {
                let t = Instant::now();
                let ed = cx.new(|cx| {
                    OrgEditor::new(doc, Some(file.clone()), InitialFold::Startup(Startup::ShowAll), th, cx)
                });
                built.set(Some((Instant::now(), ms(t))));
                ed
            })
        })
        .map_err(|e| format!("cannot open a window: {e}"))?;
    // Open: read and parse, then classify and build the rows (the platform window is created in between and
    // not counted). First frame: from the end of that until the window has painted rows (GPU setup included).
    let (built, build_ms) = built.get().ok_or("the editor was never built")?;
    let open = parse_ms + build_ms;
    wait_frame(cx, &ed, 0).await?;
    let first_frame = ms(built);
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(w, cx);
        w.draw(cx).clear(cx);
    })
    .map_err(|e| e.to_string())?;
    let global_cycle = median(repeat(cx, win, &ed, 9, || Box::new(CycleGlobal)).await?);
    let scroll_page = median(repeat(cx, win, &ed, 20, || Box::new(PageDown)).await?);
    let caret_move = median(repeat(cx, win, &ed, 20, || Box::new(Down)).await?);
    let typing = median(typing_samples(cx, win, &ed, 20).await?);
    Ok(Timing { open, first_frame, global_cycle, scroll_page, caret_move, typing })
}

/// Waits until a frame newer than `after` has been rendered and painted.
async fn wait_frame(cx: &mut AsyncApp, ed: &Entity<OrgEditor>, after: u64) -> Result<(), String> {
    let start = Instant::now();
    loop {
        let done = cx.update(|cx| {
            let e = ed.read(cx);
            e.frame_count() > after && !e.drawn_rows().is_empty()
        });
        if done {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(10) {
            return Err("no frame within 10 s".into());
        }
        cx.background_executor().timer(Duration::from_micros(200)).await;
    }
}

/// Runs `action` n times; each sample is the action plus the frame it causes (layout, paint, scene build; not the GPU submit). The
/// frame is drawn on the spot instead of waiting for the next display tick, so the figure is the work done and
/// excludes the wait for the display.
async fn repeat(
    cx: &mut AsyncApp,
    win: AnyWindowHandle,
    ed: &Entity<OrgEditor>,
    n: usize,
    action: impl Fn() -> Box<dyn Action>,
) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for _ in 0..n {
        let t = Instant::now();
        let frames = cx
            .update_window(win, |_, w, cx| {
                let before = ed.read(cx).frame_count();
                let focus = ed.read(cx).focus_handle().clone();
                focus.dispatch_action(action().as_ref(), w, cx);
                w.draw(cx).clear(cx);
                ed.read(cx).frame_count() - before
            })
            .map_err(|e| e.to_string())?;
        out.push(ms(t));
        if frames != 1 {
            return Err(format!("expected one frame for an action, got {frames}"));
        }
    }
    Ok(out)
}

/// Types "x" at a body line in the middle of the file 20 times; each sample is the insert plus the frame it
/// causes. The editor is the timing one: SHOW ALL, no path, outside any Workspace, so nothing can save it.
async fn typing_samples(cx: &mut AsyncApp, win: AnyWindowHandle, ed: &Entity<OrgEditor>, n: usize) -> Result<Vec<f64>, String> {
    cx.update_window(win, |_, w, cx| {
        let at = {
            let text = ed.read(cx).text(cx);
            let mid = text.len() / 2;
            // End of the first body (non-heading, non-blank) line at or after the middle, else of the last line.
            let mut pos = text[..mid].rfind('\n').map_or(0, |i| i + 1);
            let mut found = None;
            while pos < text.len() {
                let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
                let line = text[pos..end].trim_end_matches('\r');
                if !line.is_empty() && !line.starts_with('*') {
                    found = Some(pos + line.len());
                    break;
                }
                pos = end + 1;
            }
            found.unwrap_or(text.len())
        };
        ed.update(cx, |e, cx| e.set_point(at, cx));
        w.draw(cx).clear(cx);
    })
    .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for _ in 0..n {
        let t = Instant::now();
        let rose = cx
            .update_window(win, |_, w, cx| {
                let before = ed.read(cx).version(cx);
                ed.update(cx, |e, cx| e.insert_at_point("x", cx));
                w.draw(cx).clear(cx);
                ed.read(cx).version(cx) == before + 1
            })
            .map_err(|e| e.to_string())?;
        out.push(ms(t));
        if !rose {
            return Err("typing did not edit the timing buffer".into());
        }
    }
    Ok(out)
}
