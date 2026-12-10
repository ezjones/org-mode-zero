# emacsnext Plan 8 — Motion layer — Implementation Plan

Loop label / slug: `plan8-motion`. Not high-risk: nothing here writes, moves or deletes a user file, and no animation touches the text or the saved bytes (Global Constraints, "Motion is paint only"). No Opus review of the branch; it lands on its gate and the coordinator's diff read, unless the Task 10 read finds an animation reaching into a text path (then one Opus review, and only of that).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Motion that Emacs cannot do, one family of curves and durations everywhere: the minibuffer and M-x drop in and their rows cascade, the selection glides and the chosen row flashes; the Telescope overlay and the capture panel appear animated and capture flies into its sidebar target; folds, cycling and narrowing ease; checkboxes tick; TODO to DONE presses a key, crossfades, sweeps a strike, slides the CLOSED line in and bursts when a list is finished; hidden text (link brackets, emphasis markers, drawers, blocks) eases open as the caret enters; refiled headings slide; sidebar drags, tabs, toasts and bars move; agenda views change with a glide. All of it off with one setting or the OS's reduce-motion, and none of it ever delays a keystroke's effect.

**Architecture:**
- **`crates/en-app/src/motion/`**, a new module in en-app (the pure files import no GPUI so they test headless):
  - `tokens.rs`: every duration, curve and spring, one table (pure).
  - `curve.rs`: cubic-bezier evaluation, stagger maths, the burst particle maths (pure).
  - `events.rs`: the `MotionEvent` contract other plans emit (pure types).
  - `os.rs`: reading the OS's reduce-motion switch (per-platform, behind one function).
  - `driver.rs`: the GPUI side: `Motion` global (effective reduce flag, running count), wrappers over `with_animation` / `with_spring`, the frame-idle accounting.
  - `fx.rs`: reusable effects built on the driver: `drop_in`, `cascade`, `flash`, `pulse`, `sweep`, `burst`, `fly`, `glide`, `rotate_chevron`.
- **Existing motion moves onto the tokens**: `fold_anim.rs`' `DURATION_MS`/`ease_out`, `search_ui::FADE_MS` and `SidebarAnim` read `tokens`; their behaviour is kept.
- **Surfaces** (Tasks 3–9) each add one small `*_motion` piece next to the view it animates, and subscribe to `MotionEvent`s where the trigger lives in another plan's code.
- **No new dependency.** Everything is `gpui` (via `gpui_kit::*`) and the existing crates. `org-core`, `org-index`, `org-view`, `en-ext`, `en-search` gain no GPUI; `org-view` may gain pure data only (Task 4: the changed-row range of a fold).

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`).

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md` and the user's requests, `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md` section 2 (user, 2026-11-21: "when showing minibuffer items or capture windows it should have an animation or effects that emacs can't do"; "checking boxes, maybe expanding and collapsing inline text is animated too and so on"; "capture panels show up animated"). Prototype, direction approved: `.superpowers/mockups/reading/motion.html` (local, gitignored). The tokens below start from its CSS values.

**Base:** written against `main` at `2c0d36c`, with `loop/plan4-editing` and `loop/plan5-outline` assumed merged before Task 1 (conflict bar, lock banner, refile, sidebar drag exist). Plans 6 (lists, checkboxes, dates, tables) and 7 (agenda, capture) are written in parallel: this plan defines the event contract they emit (Shared interfaces); if a surface's source plan has not landed when its task runs, the task builds the surface against the contract with a test emitter and says so in its report; the emit call is then one line in the source plan's task.

## What GPUI can and cannot do (measured against `gpui-pre 0.3.11`, as vendored)

The plan uses only what the source shows:

- **Can:** `Animation::new(duration).with_easing(f).repeat()`, `with_animation` / `with_animations` (a closure maps the 0..1 value onto the element: `.opacity()`, margins, `left/top`, `w/h`, `bg`, `border_color`, `text_color`, `shadow`); `with_spring` (`SpringConfig { stiffness, damping, mass }`, retargetable with velocity kept, exactly what a gliding selection needs); `Window::request_animation_frame`; `Animation::with_max_fps`; built-in `linear`, `quadratic`, `ease_in_out`, `ease_out_quint`, `bounce`, `pulsating_between` easings, and any `Fn(f32)->f32` of ours (so our cubic-bezier and overshoot curves are plain functions); `svg().with_transformation(Transformation::rotate(..).with_scaling(..))` (rotate, scale and translate, SVG only, so chevrons, icons and checkmark glyphs); absolute-positioned overlay layers (`deferred`, `absolute`) for flying elements; `App::reduce_motion()` / `set_reduce_motion()`, which `with_animation` and `with_spring` already honour (they jump to the end value).
- **Cannot, and the substitute:**
  - *Per-element blur / backdrop blur / frosted panel.* Substitute: a scrim whose alpha fades, plus a shadow whose alpha and offset animate.
  - *Arbitrary scale or rotate of a div or text* (`transform: scale()` in the prototype's "keycap swells"). Substitute: tween width, height and padding of the keycap box around its centre (a size tween with offsetting margins), plus a ring: a bordered quad whose size and alpha animate. SVG glyphs use `Transformation`.
  - *Clip-path, masks, `grid-template-rows` height animation.* Substitute: an `overflow_hidden` wrapper whose height is tweened, children offset by `translateY` as `top`.
  - *Per-glyph animation of text* (the strike sweep, text reveal). Substitute: the strike is an absolutely-positioned 1 px quad whose width tweens over the measured text width; hidden marker text fades by colour alpha.
  - *Animating text width* (link brackets collapsing). Substitute: the layout changes at once and the revealed glyphs fade in (alpha); the line does not slide. Multi-line hidden blocks (drawers, `#+begin_` blocks) do tween height, over visible rows only.
  - *Layout animation of virtualised lists for free.* Rows in `uniform_list`/`list` do not animate on their own; the plan animates only rows that are drawn, from a per-row factor (as `SidebarAnim` already does).
  - *OS reduce-motion is not read by GPUI.* `App::reduce_motion` defaults to `false` and nothing in the crate sets it from the platform. Task 1 reads the OS switch itself and calls `set_reduce_motion`.
- **To verify in Task 2 (a spike, with a test):** a finished non-repeating `with_animation` stops requesting frames (the frame-idle test counts `on_next_frame` rounds after settle). If it keeps requesting one, the driver wraps each animation in a view-owned `until` and drops the element when done.

## Open questions for the user

Each has a default. The plan is written to its default.

1. **Setting shape.** *Default:* `motion` = `"system"` | `"full"` | `"reduced"` | `"off"`. `system` follows the OS's reduce-motion switch; `reduced` keeps opacity-only fades at 80 ms and drops movement, springs and bursts; `off` jumps to end values. (One boolean `reduce_motion` would also do; four states cost one match arm each.)
2. **Intensity.** The prototype's numbers (120/200/320 ms) are brisk. *Default:* use them as is; every number is in `tokens.rs`, so retuning is one file. A `motion_scale` setting (0.5..2.0) is not built.
3. **The burst when a list is finished.** *Default:* on, 12 squares, 520 ms, `full` only, once per finishing, never on file open or undo.
4. **Sound or haptics:** none.

## Builder's calls (decided here; the user can override)

- **Tokens are the prototype's, named.** `FAST` 120 ms, `MID` 200 ms, `SLOW` 320 ms; `EASE_OUT` = cubic-bezier(.2,.8,.2,1), `EASE_SPRING` = cubic-bezier(.34,1.4,.5,1) (overshoot), `EASE_IN` = cubic-bezier(.5,0,.75,0). Surface numbers (stagger 18 ms/row after a 60 ms lead, capped at 12 rows; flash `SLOW`; fly 420 ms with `EASE_IN`; pulse 620 ms; press 260 ms; burst 520 ms; chevron `MID`) are tokens too, with the prototype's values.
- **Spring for what is interactive, curves for what is a gesture.** A selection glide and a drag follow a `SpringConfig` (stiffness 520, damping 38, mass 1; retargeted when the target changes mid-flight). Entrances, flashes and sweeps are timed curves. Springs are unavailable in `reduced`.
- **Replace, do not stack.** A new trigger on the same key (same row, same checkbox) restarts or retargets that one effect, never adds a second; keys are `ElementId`s built from a serial or the row key.
- **Viewport only.** Per-row effects are built for the rows `uniform_list` asks to render. A fold that changes more than `SNAP_ROWS` (50, the sidebar's) rows snaps. A fold in the editor animates at most the rows in the viewport and the window's height change is not tweened for off-screen rows.
- **Where Emacs cannot follow:** the effects are anchored to Org meaning (a tick, a state change, a refile target), not decoration of the chrome, so they also explain what just happened (where a captured entry went, which heading moved).
- **Event contract, not coupling.** Plans 6 and 7 never call into `motion`; they `cx.emit(MotionEvent::..)` from the entity that already holds the state (Shared interfaces). Motion subscribes in the workspace. A missing subscriber costs nothing.
- **The effective flag is read per frame, not cached.** `Motion::reduced(cx)` reads the global, so a setting change applies to the next frame and a live OS switch is polled on window activation (not on a timer).
- **`ease` for GPUI is a function pointer.** `tokens::EASE_OUT.eval(t)` is called inside `.with_easing(|t| ..)`; no allocation per frame.

## Global Constraints

Plans 1–5's constraints stay binding: CLAUDE.md "Rules" and the plan 2, 3 rules (and plans 4, 5 where merged). Restated and added:

- **Motion is paint only.**
  - No animation sits between a key and its effect. A keystroke edits the buffer, the saved bytes and the caret in the same turn it does today; the animation starts after, from the new state, and never holds a render, a save, a splice or an undo step back.
  - Animated values never feed back into state: no logic reads a tween's current value except to paint.
  - An effect that is still running when the next key arrives is retargeted or snapped, never queued. Typing, `Tab`, a TODO change, a checkbox toggle and a fold all act on the final state immediately; only their painted transition takes time.
  - Animated text is the live text drawn at a different alpha or offset; no copy of text is kept for an effect (CLAUDE.md: the source text is the truth).
- **One token table.** Every duration, curve, spring and stagger constant is in `crates/en-app/src/motion/tokens.rs`. No other file contains a `Duration::from_millis` for motion, a bezier literal or a `SpringConfig::new`. The gate gets a grep for it (Task 2). `fold_anim::DURATION_MS` and `search_ui::FADE_MS` become re-exports of the tokens.
- **Reduce motion.**
  - `motion` setting (Open question 1) in `settings.json` and the settings page; `M-x motion-reduce-toggle` (registered in `en-ext` like any command, no key). `system` reads the OS: Windows `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`, Linux GNOME `gsettings get org.gnome.desktop.interface enable-animations` (read once at start and on window activation, via `std::process::Command` on a `background_spawn`, never on the UI thread; no match or error means full motion), macOS `NSWorkspace.accessibilityDisplayShouldReduceMotion` through the existing platform glue or, if none, `defaults read com.apple.universalaccess reduceMotion`.
  - Effective reduced is `setting != full && (setting != system || os_reduced)`. It is mirrored into `cx.set_reduce_motion` so GPUI's own animations (spinners, spring elements) agree.
  - `reduced`: fades 80 ms linear only, no movement, spring, flying, burst or overshoot. `off`: every effect jumps to its end value and requests no frame.
- **Idle means idle.** When no effect is running the app requests no animation frame: the `Motion` global counts running effects; a frame is requested only while the count is above zero; the count reaches zero within one frame of the last effect's end. Repeating animations (`.repeat()`) are not used except the existing spinner. A test counts frames (Task 2).
- **Viewport-proportional.** Per-row effects are created in a row's render, so work is proportional to the rows drawn. A fold, narrow, cycle or tab switch does the one existing O(lines) row rebuild and nothing more; the "which rows are changing" set is bounded by the viewport plus one screen. Task 4's test on a 100,000-line fixture asserts the effect set size and that the rebuild count equals the unanimated path's.
- **Frame budget.** Effects use `with_max_fps(60)`; a minibuffer cascade of at most 12 rows, a burst of at most 12 quads; nothing animates more than 40 elements at once (a cap in `fx` that snaps the excess).
- **Registry and keys.** No key strings outside `en-ext`. The only new registry entry is `motion-reduce-toggle` (M-x, description, Settings menu place, no key in any preset). Presets and `no_conflicts` tests are unchanged.
- **Writes.** None new. The setting is saved by the existing `AppData::write`; test writes are marked `// gate: allowed`.
- **Tests.** Headless with `#[gpui_kit::test]`; assert on state: the final state with `motion = off`, the set of running effect keys, the running count, frame counts, event order, never pixels or font metrics. Animations are driven by the test clock (`cx.background_executor().advance_clock`, `simulate_next_frame`) when a mid-flight value is asserted; those asserts are on `Motion`'s pure maths, not on layout. Linux runs set `WAYLAND_DISPLAY=`.
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 10 runs `tools/gate.sh --full`.

## Review Focus

For the coordinator's diff read (Task 10), in the order they would hurt most.

1. **No animation delays text.** Typing, TODO cycle, checkbox toggle, fold, refile, save: with `motion = full` and `off` the buffer text, the saved bytes and the caret after the same key sequence are identical, and the test does not advance the clock.
   → Task 2 `keys_apply_before_any_frame`; Task 5 `todo_cycle_text_equals_with_motion_off`; Task 6 `typing_in_hidden_marker_unaffected`.
2. **Idle is idle.** No frame requested after the last effect ends; no repeating animation left behind; a closed overlay's effect does not keep running.
   → Task 2 `frames_stop_when_idle`, `closed_overlay_clears_effects`; Task 3 `rapid_open_close_no_leak`.
3. **Big files.** A fold on a 100,000-line file creates effects for visible rows only, and rebuilds once.
   → Task 4 `fold_effects_bounded_by_viewport`, `fold_big_change_snaps`.
4. **Reduce motion is honoured everywhere.** One test walks every surface's trigger with `motion = off`, asserts no effect created and no frame requested; `reduced` asserts no movement/spring effect kinds exist.
   → Task 2 `off_creates_no_effects`; Task 10 `every_surface_respects_off`.
5. **One token table.** The gate's grep finds no stray durations or springs.
   → Task 2 gate grep; `tokens_match_prototype`.
6. **Replace, not stack.** Hammering Tab, `C-c C-t`, a checkbox, the minibuffer's arrow keys leaves one effect per key.
   → Task 3 `selection_glide_retargets`; Task 5 `repeated_todo_cycle_one_effect`.
7. **The event contract holds for plans 6 and 7.** Each `MotionEvent` is accepted by the subscriber, and unknown or stale ids are ignored without panic.
   → Task 7 `event_for_closed_file_ignored`; Task 9 `agenda_event_unknown_view_ignored`.

---

## Shared interfaces

### `motion::tokens` (Task 1; pure)

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bezier(pub f32, pub f32, pub f32, pub f32);
impl Bezier { pub fn eval(&self, t: f32) -> f32 } // monotone-x solve; eval(0)=0, eval(1)=1
pub const EASE_OUT: Bezier    = Bezier(0.2, 0.8, 0.2, 1.0);
pub const EASE_SPRING: Bezier = Bezier(0.34, 1.4, 0.5, 1.0); // overshoots past 1
pub const EASE_IN: Bezier     = Bezier(0.5, 0.0, 0.75, 0.0);
pub const FAST: u64 = 120; pub const MID: u64 = 200; pub const SLOW: u64 = 320; // ms
pub const REDUCED_FADE: u64 = 80;
pub const STAGGER_LEAD: u64 = 60; pub const STAGGER_STEP: u64 = 18; pub const STAGGER_MAX_ROWS: usize = 12;
pub const FLY: u64 = 420; pub const PULSE: u64 = 620; pub const PRESS: u64 = 260; pub const BURST: u64 = 520;
pub const BURST_N: usize = 12; pub const MAX_EFFECTS: usize = 40; pub const SNAP_ROWS: usize = 50;
pub const GLIDE: SpringConfig = SpringConfig::new(520.0, 38.0, 1.0);
pub const SHEET: SpringConfig = SpringConfig::new(380.0, 26.0, 1.0); // capture rises, slight overshoot
pub const RISE_PX: f32 = 40.0; // capture's start offset
pub const DROP_PX: f32 = 12.0; // minibuffer drop-in
```

### `motion::MotionLevel`, `Motion` (Tasks 1, 2)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum MotionSetting { System, Full, Reduced, Off }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Level { Full, Reduced, Off }
pub fn level(setting: MotionSetting, os_reduced: bool) -> Level;       // pure
pub struct Motion { /* Global: level, running: usize */ }
impl Motion {
    pub fn level(cx: &App) -> Level;
    pub fn begin(cx: &mut App) -> Token;   // running += 1
    pub fn end(cx: &mut App, t: Token);    // running -= 1 (idempotent per token)
    pub fn running(cx: &App) -> usize;
}
```

### `motion::fx` (Task 2 and after)

```rust
pub fn drop_in(el: impl IntoElement, key: impl Into<ElementId>, px: f32, cx: &App) -> AnyElement;   // opacity + translateY, MID, EASE_OUT
pub fn cascade_delay(row: usize) -> u64;                       // STAGGER_LEAD + STAGGER_STEP * min(row, STAGGER_MAX_ROWS)
pub fn flash(el, key, accent: Hsla, cx) -> AnyElement;         // bg alpha 0 -> a -> 0, SLOW
pub fn pulse(el, key, accent: Hsla, cx) -> AnyElement;         // shadow ring alpha + spread, PULSE
pub fn sweep(el, key, width: Pixels, cx) -> AnyElement;        // strike quad width 0 -> width, SLOW
pub fn fly(from: Bounds<Pixels>, to: Bounds<Pixels>, key, cx) -> AnyElement; // overlay quad, FLY, EASE_IN
pub fn burst(origin: Point<Pixels>, key, cx) -> AnyElement;    // BURST_N quads from burst_particles
pub fn burst_particles(seed: u64, n: usize) -> Vec<(f32 /*angle*/, f32 /*dist*/)>; // pure
pub fn chevron(open: bool, key, cx) -> Svg;                    // Transformation::rotate, MID
```

### `MotionEvent` (Task 2; emitted by plans 6 and 7 and by this plan's own sources)

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionEvent {
    CheckboxToggled { file: PathBuf, offset: usize, checked: bool },          // plan 6: after the splice is applied
    ListFinished { file: PathBuf, offset: usize },                            // plan 6: last unchecked box/TODO child done
    TodoChanged { file: PathBuf, offset: usize, from: Option<String>, to: Option<String> }, // plan 5/6 TODO command
    TableRealigned { file: PathBuf, first_row: usize, last_row: usize },      // plan 6: after align, line range
    CaptureOpened,                                                            // plan 7
    CaptureFiled { file: PathBuf, heading_offset: Option<usize> },            // plan 7: after the captured text is in the buffer (dirty open tab) or saved to disk (closed file)
    CaptureAborted,                                                           // plan 7
    AgendaViewChanged { from: String, to: String },                           // plan 7: view ids
    HeadingMoved { file: PathBuf, from: usize, to: usize },                   // plan 5 refile/move, after it is applied
}
```

Offsets are byte offsets in the file's text at emit time and are only used to find the row; a stale offset finds no row and the effect is dropped. Emitted from the entity that applies the change, after it applies it, on the main thread. The workspace owns the single subscriber (`motion::subscribe`).

**Amendment (coordinator, 2026-11-21, after the plan 6 and plan 9 architect rulings; tightening only).** The one `MotionEvent` type is defined once in `crates/en-editor/src/motion.rs` (en-app depends on en-editor, so the editor cannot name an en-app type). Whichever plan lands first creates it; `en-app/src/motion/events.rs` only re-exports it (`pub use en_editor::motion::MotionEvent;`) and defines no variants. Variants follow plan 6's ruling: `ListFinished` already carries `from_user: bool` (this plan's Task 5 does not add it), and `TableRealigned`'s fields are the byte offsets of the first and last row's line starts, not row numbers. Plan 7 and plan 9 add their variants to the same enum (plan 9: std-typed variants per its ruling; plan 7 per its ruling). Rulings: `docs/superpowers/reviews/plan6-org-editing/architect-1.md`, `docs/superpowers/reviews/plan9-views/architect-1.md`.

---

## File map

- Create: `crates/en-app/src/motion/{mod,tokens,curve,events,os,driver,fx}.rs`; `crates/en-app/src/{mb_motion,capture_motion,list_motion,reveal_motion}.rs` (small per-surface pieces).
- Modify: `crates/en-app/src/{lib,settings,settings_page,workspace,minibuffer,completing,search_overlay,search_ui,fold_anim,sidebar,sidebar_rows,tab_strip,file_bar,find_bar,commands,title_bar}.rs`, `crates/en-editor/src/{editor,row}.rs`, `crates/org-view/src/{fold,rows}.rs` (pure data only), `crates/en-ext/src/lib.rs` (`motion-reduce-toggle`), `tools/gate.sh` (the stray-motion-constants grep), `docs/perf.md`, `CLAUDE.md` (a "Plan 8 (motion) rules" paragraph).
- Tests: next to each file, plus `crates/en-app/tests/motion_surfaces.rs` (Task 10).

---

## Part A — tokens, setting, driver

### Task 1: tokens, curves, the setting and the OS switch (pure + settings)

**Files:** create `motion/{mod,tokens,curve,os}.rs`; modify `settings.rs`, `settings_page.rs`, `en-ext/src/lib.rs`, `lib.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `tokens_match_prototype`: `FAST/MID/SLOW == 120/200/320`, `EASE_OUT`, `EASE_SPRING`, `EASE_IN` equal the prototype's bezier numbers, `PULSE`, `FLY`, `BURST` too.
  - `bezier_endpoints_and_monotone`: `eval(0)=0`, `eval(1)=1`; `EASE_OUT` and `EASE_IN` monotone over 200 samples; `EASE_SPRING` exceeds 1.0 somewhere and ends at 1.
  - `cascade_delay_caps_at_twelve`: rows 0, 1, 11, 12, 500.
  - `burst_particles_deterministic_and_bounded`: same seed same output, `n` items, distances in 24..=64.
  - `level_matrix`: the 4 settings × `os_reduced` give the Global Constraints' table.
  - `setting_roundtrips_and_unknown_falls_back_to_system`: `settings.json` read and write (tempdir, `// gate: allowed`); an unknown string keeps the file's text and resolves to `System`.
  - `os_probe_parses_gsettings_output`: `"true\n"` → not reduced, `"false\n"` → reduced (enable-animations inverted), garbage → not reduced. (The parser is pure; the process call is not tested.)
  - `motion_toggle_command_registered`: `motion-reduce-toggle` has an M-x name, description and a Settings menu place, and no key row in any preset.
- [ ] **Step 2:** implement `tokens.rs` and `curve.rs` (Newton + bisection bezier solve; no float equality in tests: use `1e-3`), `MotionSetting`/`level`, the serde string form like `default_fold`, the settings-page row (a four-way select), the registry entry, and `os.rs` (`fn os_reduced_motion() -> bool`, per-platform `cfg`, Linux/macOS by `Command` with a 500 ms timeout, Windows by `windows-sys` `SystemParametersInfoW`, using a version already in `Cargo.lock` with `Win32_UI_WindowsAndMessaging`; if `windows-sys` is not already a dependency of `en-app`, add it under `[target.'cfg(windows)'.dependencies]`, said in the report).
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion tokens, curves, setting`.

**Acceptance:**
- every number in the prototype's CSS token block is in `tokens.rs` with the same value;
- `settings.json` accepts `motion`; an unknown value loses nothing;
- the OS probe never runs on the UI thread and a failure means full motion.

### Task 2: the driver, idle frames and the event contract

**Files:** create `motion/{driver,fx,events}.rs`; modify `workspace.rs`, `fold_anim.rs`, `search_ui.rs`, `tools/gate.sh`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `keys_apply_before_any_frame`: with `Full`, type `abc`, press Tab on a folded heading, cycle a TODO, toggle a fold: buffer text, caret and the saved bytes after each key equal the `Off` run's, and no `simulate_next_frame` or clock advance happened in between.
  - `frames_stop_when_idle`: start a `drop_in`; advance the clock past `MID`; after one more frame `Motion::running == 0` and `simulate_next_frame` returns 0 callbacks for N further rounds. (This is the spike named above; if GPUI keeps requesting frames after the end, the driver adds the `until` wrapper and the test stays.)
  - `off_creates_no_effects`: with `Off`, `drop_in`, `flash`, `pulse`, `sweep`, `fly`, `burst`, `chevron` return the element at its end state and `running == 0`; with `Reduced`, `fly`, `burst` and spring effects return the end state and `drop_in`/`flash` use `REDUCED_FADE` linear.
  - `effects_cap_snaps_excess`: starting 41 effects at once animates 40 and snaps the rest.
  - `closed_overlay_clears_effects`: dropping a view that owns effects returns `running` to 0 (the `Token` ends on drop).
  - `events_reach_subscriber_in_order`: emit 3 `MotionEvent`s, the subscriber records them in order; one for an unopened file is ignored.
  - `os_switch_applied_on_activation`: a fake probe returning reduced flips `Level` to `Reduced` after a window-activation callback, and `cx.reduce_motion()` agrees.
- [ ] **Step 2:** implement `Motion` global and `Token` (drop ends), the `fx` functions on `with_animation`/`with_spring` with our easings, the cap, the workspace subscriber (empty `match`, each surface task fills its arm), the `os_reduced` poll on activation through `background_spawn`, and re-point `fold_anim::DURATION_MS` and `search_ui::FADE_MS` at the tokens (their tests unchanged and green). Add to `tools/gate.sh` a grep that fails on `from_millis(`, `SpringConfig::new(` or `Bezier(` under `crates/en-app/src` outside `motion/tokens.rs` and test code lines marked `// gate: allowed` (and on the existing `FADE_MS`/`DURATION_MS` definitions, now re-exports).
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion driver, idle accounting and event contract`.

**Acceptance:**
- a keystroke's effect on text, caret and bytes happens with no frame in between;
- with no effect running, no frame is requested;
- `Off` and `Reduced` behave per the table;
- the gate greps for stray motion constants.

---

## Part B — the chrome

### Task 3: minibuffer, M-x, completion lists and the search overlay

**Files:** create `mb_motion.rs`; modify `minibuffer.rs`, `completing.rs`, `search_overlay.rs`, `search_ui.rs`, `workspace.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `minibuffer_open_registers_one_drop_in`: opening the minibuffer starts one effect keyed `("mb", serial)`; opening it again while open does not add a second.
  - `rows_cascade_by_visible_index`: with 30 candidates, the delay of the row at visible index `i` is `cascade_delay(i)`, rows past 12 get the 12 delay; rows scrolled into view later get no cascade (the cascade runs once per open and once per candidate-list change that replaces the whole list, not per keystroke narrowing: narrowing keeps surviving rows' effects out).
  - `selection_glide_retargets`: Down, Down, Down in 40 ms leaves one glide spring whose target is the third row's top; its velocity is kept (the pure `SpringConfig::step` is asserted once, no layout).
  - `chosen_row_flash_then_close`: Enter on a row starts a `flash` on it, the action runs in the same turn (the command's effect or the chosen file open is already done), and the panel closes after `FAST` while the flash plays; with `Off` it closes at once. A second Enter during the flash does nothing extra.
  - `command_runs_before_flash_ends`: M-x `toggle-line-numbers` (or the nearest existing no-op-free command): its setting is already changed before any frame.
  - `search_overlay_scrim_and_drop`: Telescope open starts a scrim fade (existing `FADE_MS` becomes `MID`) and a `drop_in` of the dialog; results fading in per source change use `cascade` for the first 12 rows only; stale generations (plan 3 part B) start no effect.
  - `rapid_open_close_no_leak`: 50 open/close cycles in one turn leave `Motion::running == 0` after the clock settles.
- [ ] **Step 2:** implement: the panel drops 12 px and fades (`MID`, `EASE_OUT`) with the scrim; row `i` fades and rises 4 px after `cascade_delay(i)`; the selection highlight is one absolutely-positioned quad driven by a `with_spring(GLIDE)` of its `top` (rows keep their static backgrounds, so virtualisation is untouched); Enter flashes the row's background with the accent at alpha 0.28 → 0 over `SLOW` while the panel's closing fade (`FAST`) runs. The completion list (file, buffer, refile target pickers) uses the same piece. No per-row work for rows not drawn.
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion in minibuffer, M-x and the search overlay`.

**Acceptance:**
- every minibuffer-based prompt and the Telescope overlay animate in, cascade, glide and flash;
- Enter acts in the same turn; with `off` nothing animates;
- a held Down key keeps one glide, with no frame after it stops.

### Task 4: fold, unfold, cycle, narrow and the chevrons (viewport-only)

**Files:** modify `en-editor/src/{editor,row}.rs`, `org-view/src/{fold,rows}.rs` (pure), `fold_anim.rs`, `sidebar.rs`, `sidebar_rows.rs`, `workspace.rs`; create `list_motion.rs` only if the editor needs the shared per-row factor type (reuse `fold_anim::Tween` first).

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `fold_effects_bounded_by_viewport` (100,000-line fixture from `en-cli gen-fixtures`, Linux-only tempdir): folding a top-level heading with 60,000 child lines creates effects for at most the visible rows (a viewport of 60) and the effect set size is `<= viewport + 1`; no per-line allocation proportional to the file.
  - `fold_big_change_snaps`: a change hiding or showing more than `SNAP_ROWS` drawn-or-not rows (Expand all, `S-Tab` global cycle on a book) starts no height tween and one rebuild.
  - `fold_rebuild_count_unchanged`: the number of row rebuilds for fold, unfold, cycle and narrow equals the count with `Off` (a counter in the existing rebuild path).
  - `unfold_stagger_visible_rows_only`: unfolding a heading with 8 visible children starts 8 fade/rise effects with `cascade_delay(0..8)`; the 9th child, below the viewport, none.
  - `fold_text_state_immediate`: after the key the row vector, caret (lifted to the heading if hidden) and the saved bytes are final before any frame; the animation only paints the delta.
  - `repeated_fold_one_effect`: hammering Tab on one heading leaves one tween, reversed from where it stands (the existing `Tween` retarget), never a stack.
  - `narrow_widen_fades_without_height`: narrow and widen use a viewport-wide `MID` fade of the rows that stay, with no height tween.
  - `chevron_rotates_from_state`: the chevron's rotation is a pure function of the tween value (0 → quarter turn); `Off` shows the end state.
  - `sidebar_folds_use_tokens`: the existing sidebar fold tests are green with the durations read from the tokens.
- [ ] **Step 2:** implement: `org-view` returns, with each fold change, the row range that changes (`FoldDelta { first_row, last_row }`, pure) alongside what it returns today. The editor renders the changed rows that are drawn inside a clipped wrapper whose height factor comes from `fold_anim::Tween`, the same maths the sidebar uses; children fade and rise 4 px with `cascade_delay`; the heading's chevron (SVG `Transformation::rotate`) turns with `MID`/`EASE_OUT`. The rows below the fold are laid out at their final position at once (the row model is final) and the effect paints a clip, as the sidebar does, so no layout is re-run per frame beyond the rows that move. Cycling (Tab/S-Tab) uses the same path. Narrowing uses the fade only.
- [ ] **Step 3:** `tools/gate.sh`; plus the manual timing line for `docs/perf.md` (fold of a 60,000-line subtree in `journal.org`-sized fixture, motion on vs off: the difference must be within noise, said in the report). Commit `feat: motion for fold, unfold, cycle and narrow`.

**Acceptance:**
- folding or unfolding on a 100,000-line file creates effects only for the drawn rows and rebuilds once;
- the caret, text and bytes are final at the keystroke;
- chevrons rotate in the editor gutter and the sidebar; `off` shows no motion.

---

## Part C — Org meaning

### Task 5: checkbox tick and the TODO cycle

**Files:** create `list_motion.rs`; modify `en-editor/src/row.rs`, `en-app/src/workspace.rs`, `motion/fx.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `checkbox_event_starts_one_tick`: `MotionEvent::CheckboxToggled { checked: true }` for a drawn row starts one effect keyed by `(file, offset)`: the box fills (colour crossfade, `FAST`) and a check glyph (SVG) draws in by `Transformation` scale 0.6 → 1 with `EASE_SPRING`; `checked: false` reverses (fade out, no overshoot); a row not drawn or a stale offset starts nothing.
  - `checkbox_toggle_text_immediate`: the splice (`[ ]` to `[X]`) is applied and saved before the event is handled.
  - `todo_cycle_effects_set`: `TodoChanged { to: Some("DONE") }` starts: a keycap press (size tween 100% → 92% → 100% with ring, `PRESS`, `EASE_SPRING`), a colour crossfade of the keyword (`MID`), a strike sweep over the heading text (`SLOW`, width of the measured text from the display row, clamped to the row), and, when the file gains a `CLOSED:` line (the event's text check, not the event), a height + fade slide-in of that line (`MID`).
  - `todo_to_todo_only_crossfades`: TODO→NEXT crossfades and presses; no sweep.
  - `done_to_none_removes_sweep`: clearing the keyword reverses the sweep (`FAST`) and slides the CLOSED line out.
  - `repeated_todo_cycle_one_effect`: `C-c C-t` five times in 100 ms leaves one effect set for that heading, retargeted to the last state.
  - `todo_cycle_text_equals_with_motion_off`: key sequence → identical buffer, undo stack and bytes at `Full` and `Off` (no clock advance).
  - `list_finished_burst_once`: `ListFinished` starts one `burst` of `BURST_N` quads (at `Full`; none at `Reduced`/`Off`); a second event for the same offset within `BURST` replaces it; opening a file, undo and redo emit no `ListFinished`, so no burst (the source plan emits it only from a user toggle; this task asserts the subscriber ignores `ListFinished` when `cx` marks the change as an undo/redo, via a flag on the event's emitter, `from_user: bool` added to `ListFinished`).
  - `burst_in_overlay_layer_does_not_resize_row`: the burst is an absolute overlay; the row's measured height is unchanged (row-height model asserted, not pixels).
- [ ] **Step 2:** implement the effects named; the keycap press uses a width/height tween on the keyword chip's box with centred margins (no div scale), the strike sweep is a 1 px quad with `width` tween, the burst uses `burst_particles`; all keyed by `(file, offset)`; the workspace's `MotionEvent` arms look the row up among drawn rows and drop the event otherwise. Without plan 6/7 landed, the keywords and boxes of the existing renderer are used and the event is emitted by a test emitter plus a dev-only `M-x motion-demo-todo` command, removed in Task 10 if the real emitters exist.
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion for checkboxes and TODO changes`.

**Acceptance:**
- ticking a box, changing a TODO state and finishing a list play the prototype's four moments;
- the text and the saved bytes are the same with motion `off`;
- undo, redo and file open play nothing.

### Task 6: inline expand/collapse of hidden text

**Files:** create `reveal_motion.rs`; modify `en-editor/src/{editor,row}.rs`, `org-view/src/display.rs` (pure: which spans are concealed on a row, already there; add the transition set), `workspace.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `caret_enter_reveals_markers`: moving the caret into `*bold*` / `[[url][label]]` / `/it/` starts one fade-in of the marker spans on that row (alpha 0 → faint colour, `MID`), keyed `(row)`; moving out fades them out; the row's display text (what is drawn: markers shown or concealed) is final at the keypress.
  - `reveal_only_for_caret_row`: only rows with the caret, and the row the caret just left, have effects (at most 2).
  - `drawer_and_block_toggle_height`: entering a `:PROPERTIES:` drawer or `#+begin_src` block that is concealed/collapsed (as plan 5 and CLAUDE.md define "closed before the next headline") eases the row group's height with `MID`, for visible rows only, and snaps above `SNAP_ROWS`; an unclosed one is plain text and starts nothing.
  - `typing_in_hidden_marker_unaffected`: inserting a character at the boundary of a concealed span gives the same text, caret and bytes at `Full` and `Off`; no clock advance.
  - `reveal_keystroke_burst_one_effect`: moving the caret across 10 links in 10 key repeats leaves effects only for the current and the previous row.
  - `no_effect_on_scroll`: scrolling to rows that already show concealed text starts no effect (reveal fires on caret moves and on pointer-driven caret moves, never on scroll or file open).
- [ ] **Step 2:** implement per the substitutes (marker alpha fade, no width tween; blocks/drawers a height tween in an `overflow_hidden` wrapper). The transition is computed from `(old_caret_row, new_caret_row)` on the caret-moved path, O(1) per move, never from the document. Link labels and URLs share the same colour-alpha mechanism.
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion for inline reveals`.

**Acceptance:**
- hidden text fades in as the caret enters and out as it leaves; drawers and blocks open with a height ease;
- at most two rows carry an effect; scrolling and opening files animate nothing.

### Task 7: capture panel, fly to the sidebar target, target pulse and badge

**Files:** create `capture_motion.rs`; modify `workspace.rs`, `sidebar_rows.rs`, `motion/fx.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `capture_opened_springs_in`: `CaptureOpened` starts a `with_spring(SHEET)` of the panel's offset from `RISE_PX` to 0 plus a `MID` opacity fade and a scrim fade; the panel's input has focus at the event (focus is never animated).
  - `capture_filed_flies_to_target`: `CaptureFiled { file, heading_offset }` starts a `fly` from the panel's bounds to the sidebar row of that file (the heading's row if the heading is visible, else the file row, else, when the sidebar is hidden or the row is not drawn, the sidebar's edge or a plain `FAST` fade out); `FLY` with `EASE_IN`; the panel is removed from layout at once and the flying quad is the only thing left; the entry is already saved before the event.
  - `target_pulses_then_badge_counts`: at the fly's end the target row's ring pulses (`PULSE`), and a count badge shows the number of entries filed there this session and pops in (`MID`, `EASE_SPRING` on its size and a 3 px rise); filing twice within `PULSE` retargets the pulse and increments to 2.
  - `badge_fades_after_idle`: the badge fades out 6 s after the last filing (a one-shot timer by `cx.background_executor().timer`, cancelled by a new filing); no repeating animation; nothing is persisted.
  - `capture_aborted_fades_out`: `CaptureAborted` fades the panel out over `FAST`, no fly.
  - `event_for_closed_file_ignored`: `CaptureFiled` for a path the sidebar does not hold (outside the root, or filtered) never panics and ends in the plain fade out.
  - `capture_motion_off_closes_at_once`: at `Off` none of the above creates an effect.
- [ ] **Step 2:** implement, from the emitting entity's bounds captured when the panel renders (stored as `Bounds<Pixels>` in a `Cell` by `on_prepaint`/the layout callback the minibuffer already uses, not measured by logic). The flying element is an overlay (`deferred`) quad of the same size, border and shadow as the panel with no text (the text is not copied: a small summary chip stands in); it shrinks by tweening width/height to the target row's size while its alpha goes to 0.
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion for the capture panel`.

**Acceptance:**
- capture rises with a spring, files by flying to its file in the sidebar, the target pulses and a count badge shows;
- every missing-target path degrades to a fade;
- the entry is on disk and the panel gone before any frame.

---

## Part D — moves, drags, views and chrome

### Task 8: refile/move, sidebar drag and tabs

**Files:** modify `sidebar.rs`, `sidebar_rows.rs`, `tab_strip.rs`, `workspace.rs`, `en-editor/src/row.rs`.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `heading_moved_slides_in_editor`: `HeadingMoved { from, to }` within the open file starts a slide on the moved heading's first drawn rows: the old position is gone (text final), the heading rows at the new offset start at the vertical distance to the old position (clamped to one viewport; if `from` is off-screen, a drop-in from above or below by `DROP_PX * 2`) and ease to 0 with `MID`, `EASE_OUT`; a `FAST` accent underlay marks it; rows not drawn get none; a move across files shows only the arrival (target) in the open file.
  - `heading_moved_sidebar_rows_slide`: the sidebar rows between `from` and `to` use plan 5's existing fold factor path to slide, capped at `SNAP_ROWS`.
  - `sidebar_drag_follows_spring`: while dragging, the ghost follows the pointer with `GLIDE` (retargeted each move, no queue), the drop line and target highlight fade in/out (`FAST`); drop starts the arrival effect; Escape fades the ghost back to its origin (`MID`) and no effect remains.
  - `drag_does_not_delay_drop`: the drop resolves and the splice/move engine runs in the drop's turn; the ghost's settle is paint only.
  - `tab_open_close`: a new tab's label expands in width from 0 (clipped wrapper, `MID`) and fades; closing shrinks and fades before removal from the list, the state (buffers, saves, focus to the neighbour) final at the click; middle-clicking five tabs quickly leaves five independent keyed effects, none left running at the end.
  - `tab_switch_underline_glides`: the active-tab underline is a single quad with `GLIDE`.
  - `tab_dirty_dot_fades`: the dirty/saved dot crossfades (`FAST`); the conflict/lock marker does not animate (an immediate safety signal).
  - `sidebar_toggle_slides` (amendment, user request #153): toggling the sidebar (`C-\` / the title-bar icon) eases its width between 0 and its set width (clipped wrapper, `MID`, `EASE_OUT`); the sidebar's shown/hidden state and focus are final at the key press; toggling again mid-slide retargets from the current width; `off`/reduced motion snaps.
- [ ] **Step 2:** implement with the `fx` pieces; the editor slide reads the `HeadingMoved` offsets and does nothing else. No logic reads tween values.
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion for moves, drag and tabs`.

**Acceptance:**
- a refiled or moved heading visibly slides to where it went; dragging has a ghost that follows with a spring;
- tabs open, close and switch with motion, while their state is final at the click;
- the sidebar slides open and closed when toggled (#153).

### Task 9: toasts, bars, agenda view change and table realign

**Files:** modify `file_bar.rs`, `find_bar.rs`, `title_bar.rs`, `workspace.rs`, `motion/fx.rs`; the agenda view and table renderers named below when plan 7 / 6 have landed.

- [ ] **Step 1: tests first** (Expected: FAIL):
  - `bar_slides_down_and_pushes`: conflict bar, lock banner, deleted bar, not-UTF-8 bar, find bar and echo/toast appear with a height tween of the bar's wrapper (0 → bar height, `MID`) and fade; the editor area below is laid out at the final size at once (the editor never waits), the bar's wrapper paints the clip.
  - `bar_dismiss_reverses`: dismiss and resolve (reload, keep mine) shrink and fade out over `FAST`; a bar replaced by another of the same kind (a new conflict) restarts, not stacks.
  - `safety_bars_never_delay`: the conflict bar and lock banner are in the layout and focusable at the event; save and "Save anyway" act at once even while the bar animates.
  - `toast_slides_and_fades_out`: an echo message rises 8 px and fades in; after its existing lifetime it fades out; a new message replaces the old one's effect.
  - `agenda_event_unknown_view_ignored`: `AgendaViewChanged { from, to }` with ids the agenda does not hold is ignored; with known ids the old view's rows fade out (`FAST`) while the new rows fade in with `cascade` (first 12 rows) and the view-switcher indicator glides (`GLIDE`); the filtered rows are final at the event (no query waits on the animation).
  - `agenda_rows_viewport_only`: a 5,000-item view starts effects for drawn rows only.
  - `table_realigned_flash`: `TableRealigned { first_row, last_row }` flashes the changed rows' background at accent alpha 0.14 → 0 (`SLOW`), at most the drawn rows of the range; the aligned text is already in the buffer.
  - `bars_off_no_effect`: at `Off` bars show instantly.
- [ ] **Step 2:** implement. If plan 6 or 7 has not landed, build the subscriber arms and test them with the test emitter, and leave one line in the report naming the emit points the other plans must add (the Shared interfaces list is the contract).
- [ ] **Step 3:** `tools/gate.sh`. Commit `feat: motion for bars, toasts, agenda and tables`.

**Acceptance:**
- bars and toasts slide and fade without ever holding back the safety action;
- agenda view changes glide and cascade; table realigns flash the changed rows;
- unknown or stale events are ignored.

### Task 10: full gate, Windows check and the visual check

**Files:**
- Modify: `docs/perf.md` (a "Motion" line: idle CPU with an overlay open and closed, a fold of the largest subtree with motion on and off, on Windows); `CLAUDE.md` (a "Plan 8 (motion) rules" paragraph: tokens in one file, paint only, idle means idle, `motion` setting; the writer list unchanged); remove the dev-only `motion-demo-*` commands if their real emitters exist.
- Create: `crates/en-app/tests/motion_surfaces.rs` with `every_surface_respects_off`: for each `MotionEvent` and each trigger in Tasks 3–9, at `Off` no effect is created and no frame is requested; at `Reduced` only fades exist (effect kinds listed by `fx`).

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** The coordinator reads the whole diff against the Review Focus, in particular that no text, save or undo path references `Motion`, and that no per-row effect is created outside a render path (grep for `Motion::begin`).
- [ ] **Step 3:** Make the scratch root `~/emacsnext-scratch/check/` (and `C:\Users\<user>\emacsnext-scratch\check\`), never `~/org` or the Windows org folder: copies of `tasks.org` and a daily file, a file with a 10-item checklist and a table, `en-cli gen-fixtures`'s `journal.org` and the 100,000-line fixture, a file with links, emphasis, a drawer and a closed block.
- [ ] **Step 4:** `tools/run-windows.sh --build`, then time the fold and the idle CPU on both roots for `docs/perf.md`. Commit `docs: motion timings on Windows`.
- [ ] **Step 5:** Ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' and try …"`, with this checklist:
  - **Minibuffer:** `M-x` (drop-in, rows cascade, arrows glide, Enter flashes), `C-x b`, `C-x C-f`, refile picker; Telescope `C-c s`, switching sources.
  - **Folds:** Tab on a heading, `S-Tab` cycling, narrow and widen, Expand all on a book (it snaps), chevrons; the 100,000-line file: folding stays instant.
  - **TODO:** `C-c C-t` through TODO, DONE, none (press, crossfade, strike sweep, CLOSED slide); tick boxes (tick draws); finish a 10-item list (burst); undo shows no burst.
  - **Inline:** move the caret across links, `*bold*`, a drawer and a block: markers fade, blocks open; type at the edges: no lag.
  - **Capture** (if plan 7 has landed): `C-c c` rises with a spring, file it (flies to the file, target pulses, badge shows), abort it.
  - **Moves:** refile a heading (slides), drag in the sidebar (ghost follows), open and close tabs, trigger the conflict bar (edit in Emacs) and the lock banner: they slide, and "Save anyway"/reload act at once.
  - **Reduce motion:** set `motion` to `reduced` (fades only), to `off` (nothing moves), to `system` and flip Windows' Settings, Accessibility, Visual effects, Animation effects, and reactivate the window: it follows.
  - **Idle:** with Task Manager open, an idle window sits at the same CPU as before this plan.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## Notes for later plans

- Rich views (plan 9: property cards, kanban, saved views) reuse `fx` (a card dragged between columns glides with `GLIDE`; a state change flies like capture); they add events to `MotionEvent`, not new timing constants.
- The reading view (#148) may want shared-element transitions between the editor and reading modes (a crossfade of rows is possible; a morph is not).
- A `motion_scale` setting and per-surface switches if the user finds some effects too much.
- If gpui-kit later exposes backdrop blur or arbitrary element transforms, `fx::drop_in` and `fx::press` are the two places to upgrade; nothing else depends on the substitutes.
