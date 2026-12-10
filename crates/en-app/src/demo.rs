//! `en-app --demo-script FILE`: a dev-only driver for screenshots and video (`tools/capture-media.sh`).
//!
//! Grammar, one step per line (blank lines and lines starting `#` are skipped):
//! `wait <ms>`, `cmd <command-id>`, `type <text>`, `open <path relative to the root>`, `mark <name>`.
//! The whole file is parsed first: an unknown or malformed line is an error before anything runs. A demo run never
//! saves: autosave is off and the save commands are refused (here by `parse`, and in `Workspace::save_file`).
use crate::workspace::Workspace;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Commands a demo script may not run: they write a user file.
const SAVE_COMMANDS: &[&str] = &["app::save", "app::save_anyway", "app::keep_mine"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Wait(u64),
    Cmd(String),
    Type(String),
    Open(PathBuf),
    Mark(String),
}

/// Parses a whole script; the error names the line.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        let n = i + 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let arg = rest.trim();
        let bad = |why: &str| format!("line {n}: {why}: {line}");
        out.push(match verb {
            "wait" => Step::Wait(arg.parse().map_err(|_| bad("wait needs milliseconds"))?),
            "cmd" => {
                if en_ext::command(arg).is_none() {
                    return Err(bad("unknown command id"));
                }
                if SAVE_COMMANDS.contains(&arg) {
                    return Err(bad("a demo run never saves"));
                }
                Step::Cmd(arg.to_string())
            }
            // The text is everything after the first space, as written.
            "type" if !rest.is_empty() => Step::Type(rest.to_string()),
            "open" => {
                let p = PathBuf::from(arg);
                let plain = p.components().all(|c| matches!(c, std::path::Component::Normal(_)));
                if arg.is_empty() || !plain {
                    return Err(bad("open needs a path inside the root"));
                }
                Step::Open(p)
            }
            "mark" => {
                if arg.is_empty() || arg.contains(char::is_whitespace) {
                    return Err(bad("mark needs one name"));
                }
                Step::Mark(arg.to_string())
            }
            _ => return Err(bad("unknown line")),
        });
    }
    Ok(out)
}

/// How long the runner idles between typed characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    pub per_char_ms: u64,
    /// Idle between looks while an `open` finishes; 0 yields to the executor instead of sleeping.
    pub poll_ms: u64,
    /// Draw a frame by hand after each step (a headless window paints only when asked; a real one does by itself).
    pub redraw: bool,
}

impl Pace {
    /// A person typing, for video.
    pub fn typing() -> Pace {
        Pace { per_char_ms: 45, poll_ms: 20, redraw: false }
    }
    /// No pauses: tests.
    pub fn none() -> Pace {
        Pace { per_char_ms: 0, poll_ms: 0, redraw: true }
    }
}

/// Returns to the executor once, so queued tasks run.
async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|task| {
        if yielded {
            return std::task::Poll::Ready(());
        }
        yielded = true;
        task.waker().wake_by_ref();
        std::task::Poll::Pending
    })
    .await
}

async fn settle(cx: &mut AsyncApp, win: AnyWindowHandle, pace: Pace) {
    if pace.poll_ms > 0 {
        pause(cx, pace.poll_ms).await;
    } else {
        yield_now().await;
    }
    if pace.redraw {
        // Two frames: the first lands the focus, the second registers the focused view's input handler.
        for _ in 0..2 {
            cx.update_window(win, |_, window, cx| window.draw(cx).clear(cx)).ok();
        }
    }
}

async fn pause(cx: &mut AsyncApp, ms: u64) {
    if ms > 0 {
        cx.background_executor().timer(Duration::from_millis(ms)).await; // gate: allowed
    }
}

/// Runs `steps` against the workspace. Each `mark` prints `demo-mark <name> <ms since start>` to stderr and is
/// returned. A command goes through `Workspace::run_command`; typed text goes to whatever has the focus.
pub async fn run(
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    steps: Vec<Step>,
    pace: Pace,
    cx: &mut AsyncApp,
) -> Result<Vec<(String, u64)>, String> {
    let start = Instant::now();
    let mut marks = Vec::new();
    for step in steps {
        match step {
            Step::Wait(ms) => pause(cx, ms).await,
            Step::Cmd(id) => {
                cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(&id, window, cx)))
                    .map_err(|e| e.to_string())??;
                // The action is dispatched from a deferred effect: let it land before the next step.
                settle(cx, win, pace).await;
            }
            Step::Open(rel) => {
                cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&rel, window, cx)))
                    .map_err(|e| e.to_string())?;
                // The file is read off the UI thread: the next step needs it shown.
                let full = ws.read_with(cx, |w, _| w.root().join(&rel));
                let mut looks = 0u32;
                while !ws.read_with(cx, |w, cx| w.editor().is_some_and(|e| e.read(cx).path(cx) == Some(&full))) {
                    looks += 1;
                    if looks > 2000 {
                        return Err(format!("open {}: the file did not open", rel.display()));
                    }
                    settle(cx, win, pace).await;
                }
            }
            Step::Type(text) => {
                for ch in text.chars() {
                    let s = ch.to_string();
                    let key = if ch == ' ' { "space".to_string() } else { s.clone() };
                    let k = Keystroke { modifiers: Modifiers::default(), key, key_char: Some(s) };
                    cx.update_window(win, |_, window, cx| {
                        window.dispatch_keystroke(k, cx);
                    })
                    .map_err(|e| e.to_string())?;
                    pause(cx, pace.per_char_ms).await;
                }
            }
            Step::Mark(name) => {
                let at = start.elapsed().as_millis() as u64;
                eprintln!("demo-mark {name} {at}");
                marks.push((name, at));
            }
        }
    }
    Ok(marks)
}

/// Starts the script on the window just opened, prints `demo-done` and quits at its end; a failing command ends the
/// process with status 1.
pub fn start(win: AnyWindowHandle, ws: Entity<Workspace>, steps: Vec<Step>, cx: &mut App) {
    cx.spawn(async move |cx| {
        // Let the first frame and the index open settle before the first step.
        pause(cx, 1500).await;
        if let Err(e) = run(win, ws, steps, Pace::typing(), cx).await {
            eprintln!("en-app: demo script: {e}");
            std::process::exit(1);
        }
        // `tools/capture-media.sh` stops its recording on this line; the window stays up a moment, then the app quits.
        eprintln!("demo-done");
        pause(cx, 1000).await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}
