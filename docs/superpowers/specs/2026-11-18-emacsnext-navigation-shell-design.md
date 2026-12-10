# emacsnext: search, minibuffer, menus, settings, themes and key presets (design)

Status: approved by the user (2026-11-18). Extends `2026-11-17-emacsnext-design.md`; the user's
decisions are recorded there under "Decided by the user" (2026-11-18). This becomes **plan 3**; editing and
saving move to plan 4, outline commands (with sidebar drag and refile) to plan 5, export to plan 6.

## Why

After the plan 2 viewer, the user wants to get around the way they do in Emacs (`M-x`, `M-r`
consult-org-heading, `C-\` consult-ripgrep, `C-c s` find file) and wants the app to feel like a full
Windows/macOS app (menus, a settings page, themes, the platform's shortcuts when chosen). Their Emacs runs
`doom-molokai`, icomplete-vertical with orderless.

## Goals

1. **Search (Telescope-style), copied from ezwrite's** (`ezw-core/src/search.rs`, `ezw-desktop/src/overlays/search.rs`,
   `search_ui.rs`): a centred overlay, 80% × 72% of the window, input on top, results on the left (46%), a live
   preview on the right drawn by org-view (rendered headings, the match a third of the way down), key hints at the
   bottom; up/down and `C-n`/`C-p` move, Enter opens at the match, Escape closes. Four sources, one overlay:
   - **Text** (`C-\`): ezwrite's search ported to Org: paragraph units, every query word must match a word or a
     word prefix, case and accent folded, ranked phrase-in-heading > phrase > sentence > paragraph, a one-line
     excerpt with the matched words highlighted, 60 results. The corpus (all indexed files' text; the user's
     `~/org` is 540 files, 17.8 MB) is built on a background thread when the index loads and kept in memory.
   - **Headings** (`M-r`): every heading in the index, fuzzy (nucleo), words in any order (orderless), each row
     annotated with its file, outline path, TODO and tags (like consult-org-heading + marginalia).
   - **Files** (`C-c s`): files by title and path, fuzzy.
   - **Tabs** (`C-x b`): open tabs, fuzzy.
   Tab cycles the source inside the overlay. Each keystroke answers within one frame where it can and never
   blocks typing: queries run off the UI thread, stale answers are dropped (ezwrite's generation counter).
   Budget: 50 ms per keystroke over the user's corpus (spec).
2. **Minibuffer: vertico + orderless + marginalia + consult + embark, built in.** Emacs users should feel at
   home with no packages to install. It is not a one-line prompt and not a VS Code / Obsidian palette:
   - **Where:** docked at the bottom of the window. While idle it is the one-line echo area ("Narrowed to …",
     "Saved settings"). When a command reads input it grows into a prompt plus a vertical candidate list
     (vertico), up to 15 rows (setting; it grows as needed, like `resize-mini-windows`). The list sits above the
     prompt, the best candidate next to it (vertico-reverse, as the user asked: suggestions from the bottom up);
     a setting flips it to the top-down layout.
   - **Completion as you type (orderless):** the input is split on spaces into components, matched in any order;
     each component matches literally, as a prefix, as an initialism or flex, with orderless's dispatchers: `!x`
     excludes, `=x` literal, `^x` prefix, `x$` suffix, `~x` flex, `%x` accent-folded. Each component's matches are
     highlighted in its own colour. Case is ignored unless the input has a capital (smart case).
   - **Annotations (marginalia):** right-aligned, muted: commands show their key in the active preset and a
     one-line description; files show folder, size and modified time; headings show file, outline path, TODO and
     tags; tabs show the path and whether they are narrowed; themes show dark/light and a swatch; settings show
     the current value.
   - **Sorting and history (vertico + savehist + prescient):** recently and often chosen candidates first, then by
     length and alphabet; `M-p` / `M-n` walk the history of that prompt; history is saved between runs.
   - **Groups and narrowing (consult):** candidates from several sources show under group headers (`C-x b`: Tabs,
     Recent files, Files); typing a narrowing key and space (`t `, `r `, `f `) limits to one source, `<` lists the
     keys.
   - **Live preview (consult):** moving through candidates previews them (a heading is shown in the editor, a
     theme is applied, a file opens in a preview tab); `C-g` / Escape restores what was there.
   - **Actions (embark):** `C-.` on the current candidate lists actions in a small which-key-style popup (open,
     open in a split, narrow to it, reveal in the sidebar, copy its path or ID, describe the command); `C-,`
     (embark-collect) opens the current candidate list as a tab.
   - **Keys:** `C-n`/`C-p` and the arrows move (wrapping, `vertico-cycle`), `C-v`/`M-v` page, `M-<`/`M->` first and
     last, Tab inserts the candidate (completes the common part for paths), Enter accepts, `M-RET` accepts the
     input as typed, `C-g` / Escape quits, a count "12/340" shows by the prompt (`vertico-count`). Recursive
     minibuffers are allowed.
   - **Commands that use it:** `M-x` (`alt-x`, `escape x`): every command by name (`narrow-to-subtree`);
     `C-x C-f` find-file with path completion (vertico-directory: Backspace after `/` deletes a whole component,
     `~/` jumps home, any path allowed, folders end in `/`); `C-x d` open folder (sets the root); `C-x b` switch
     buffer (tabs, recent files, files); `M-x load-theme`; `M-s l` consult-line (lines of this file, live preview);
     `M-s o` consult-outline (headings of this file); `M-x describe-key`, `describe-command`; settings by name
     (`M-x customize-variable`).
3. **Menu bar in the title bar:** File, Edit, View, Go, Help, drawn by the app (GPUI has no Windows menu bar).
   Every item is a command id from `en-ext` and shows its key in the active preset. File: Open File…, Open
   Folder…, Close Tab, Settings, Quit. Edit: Undo, Cut, Copy, Paste, Select All (disabled until plan 4), Find in
   Files. View: Sidebar, Properties Panel, Show Markup, Zen, Theme ▸. Go: Back, Forward, Go to Heading, Go to
   File, Switch Tab, Execute Command (M-x). Help: Keyboard Shortcuts, About. Menus open by click; F10 opens the
   first (Emacs's `menu-bar-open`); in the Windows preset Alt and Alt+letter open them too (in the Emacs and
   macOS presets Alt is Meta / Option).
4. **Settings page:** a "Settings" tab (`M-x settings`, File ▸ Settings, `ctrl-,` in the Windows and macOS
   presets) with sections: Appearance (theme, text size, text width, Show markup, fade in zen), Keys (preset:
   Emacs / Windows / macOS, and the active table, read-only), Files (root folder with Change…), Sidebar (counts,
   width), Startup (default fold). Changes apply at once and are saved (through `app_data.rs`).
5. **Doom themes:** doom-molokai (the default: the user's Emacs theme), doom-one, doom-one-light, doom-vibrant,
   doom-nord, doom-gruvbox, doom-dracula, doom-solarized-dark, doom-solarized-light, doom-tokyo-night. Each
   theme is doom's palette (bg, fg, base0-8, red, orange, green, teal, yellow, blue, dark-blue, magenta, violet,
   cyan) mapped to the app chrome and to Org faces the way doom-themes maps them (org-level-1..8, TODO/DONE,
   tags, dates, blocks, links), so headings get doom's per-level colours. Colour values are copied from
   doom-themes (MIT; its licence notice ships with the app). A "System" choice follows the OS light/dark between
   a chosen dark and a chosen light theme.
6. **Key presets:** Emacs (default; today's bindings plus the new ones), Windows (Ctrl+O open, Ctrl+Shift+O open
   folder, Ctrl+P go to file, Ctrl+Shift+F search text, Ctrl+, settings, Ctrl+W close tab,
   Ctrl+Tab, Alt+Left/Right, F11 zen, arrows/Home/End/PageUp/PageDown; Ctrl+Shift+P and Alt+X open the minibuffer),
   macOS (the same with Cmd, Cmd+, settings, Ctrl+Cmd+F zen). Tab/Shift+Tab folding and the Org keys
   (`C-c C-…`) stay in every preset. Switching presets rebinds live. Presets are tables in `en-ext`; the menus,
   the minibuffer and the settings page read the active table.

## Non-goals here

Editing, saving and clipboard (plan 4; Edit items exist but are disabled). Sidebar drag and refile (plan 5).
User-written theme files and a keymap editor (later; themes and presets are data in `en-ext`/`en-app` so they
can follow). Runtime plugins.

## Approach

One registry of commands in `en-ext` (id, name, description, menu place) drives the minibuffer, the menus,
the settings key table and the presets, so a command added once shows up everywhere (and plugins later add to
the same registry). Search is two parts: a pure search core (ezwrite's text search, an orderless matcher with its dispatchers, and
sorting with history) in a new GPUI-free crate `en-search`, shared by the Telescope overlay and the minibuffer,
and the GPUI views in `en-app`. The minibuffer is a completion framework of its own: a command asks it for input
from one or more candidate sources (each with an annotator, a group, a preview and actions), the way Emacs's
`completing-read` works with vertico, marginalia, consult and embark on top; it is not gpui-component's
VS Code-shaped `Command`. The Telescope overlay keeps the big-preview searches (text, headings across files,
files); the minibuffer does commands and everything else, with the same matcher.
Alternatives considered: gpui-component's `Command` palette (rejected: the user wants Emacs's minibuffer, not a
centred palette); grep crates searching disk per query (rejected for now: 17.8 MB fits in memory and ezwrite's
in-memory search already meets its budget; revisit if the corpus grows past ~200 MB).

## Left to the builder (plan and architect)

Task split; nucleo vs a ported ezwrite `fuzzy` for the small sources; exact doom face mapping per theme; the
icons in the menu bar; how history is stored.
