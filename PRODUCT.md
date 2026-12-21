# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Plain static HTML, CSS & vanilla JS (zero build step, deploy anywhere)

## Users

- **Org-mode veterans** who live in plain `.org` files, outlines, TODO states, agendas, and capture workflows, and want native GPU speed and zero configuration instead of wrestling with Emacs setup or sluggish rendering.
- **Plain-text and PKM writers** (Obsidian, Notion, Logseq users) curious about Org-mode's outline power, structured tasks, visual agenda, and document export without having to learn Emacs first.

## Product Purpose

Org Mode Zero is a fast, native, GPU-drawn editor and organiser for plain `.org` files written in Rust on GPUI. The website's job is to introduce **"Org mode without Emacs"** with authentic proof (real app screenshots, Emacs 30.2 golden parity, measured performance, and plain-text file safety) and convert visitors into downloading the free Windows, Linux, or macOS pre-release binary.

## Positioning

A single native Rust/GPUI desktop binary that operates directly on plain `.org` files with Emacs 30.2 golden-checked Org behaviour, byte-splice lossless editing (untouched bytes never change), atomic saves, visual Day/Week/Month/TODO agendas, instant fuzzy search, and built-in Typst publishing — with zero Emacs installation or config required.

## Operating Context

- Desktop knowledge work, long-form writing, project planning, and daily task management across local folders of `.org` files (`~/org` or any `--root <folder>`).
- Coexists safely alongside Emacs (respects `.#` lock files, preserves CRLF/LF endings and UTF-8 BOM, detects external edits by hash before saving).
- Free and open source (GPL-3.0-or-later); desktop binaries via GitHub Releases (`ezjones/org-mode-zero`) with `SHA256SUMS` verification.

## Capabilities and Constraints

- **Outline & Org editing:** fold, cycle, narrow, promote, demote, refile (by key or sidebar drag), split panes on one file, TODO states with Org logging, lists, checkboxes, dates, priorities, and tables — checked against Emacs 30.2 goldens.
- **Visual agenda & quick capture:** Day, Week, Month, and TODO views; global quick capture (`Ctrl+Alt+Space`) with drafts and refile.
- **Navigation:** instant fuzzy search (`nucleo-matcher`), `M-x` command palette, `which-key`, link hover previews.
- **Writing & themes:** writing stats with word goals, zen mode, 10 bundled Doom themes, reduced/disabled motion option, bundled iA Writer & Geist fonts.
- **Reader & export:** live preview of exported documents with 12 built-in templates (Document, Article, Report, Novel, Story, Standard & Plain Manuscript, Resume — Classic & Modern, Cover Letter, Letter, Ebook); exports to PDF (Typst), Word (DOCX), EPUB, HTML, and Markdown.
- **Key presets:** Emacs, Windows, and macOS presets from one unified command registry.
- **Distribution constraints:** Free to use, open source (GPL-3.0-or-later). Currently on the pre-release channel (`v0.1.5` via GitHub Releases with `SHA256SUMS`) for **Windows 10/11 (x64)** (unsigned portable zip; SmartScreen warns *More info › Run anyway*), **Linux (x64)** (portable AppImage needing Vulkan and Wayland or X11, plus a `tar.gz` archive requiring glibc 2.39+), and **macOS (Apple Silicon arm64)** (native Metal `.dmg` built on GitHub Actions; unnotarised pre-release, allow in *System Settings › Privacy & Security*, not yet tested on a real Mac). Pre-release warning: users should back up their notes first.

## Brand Commitments

- **Product name:** Org Mode Zero
- **Site title / headline commitment:** "Org mode without Emacs" (user-pinned)
- **Visual proof commitment:** Must feature real screenshots captured directly from the running Org Mode Zero app (user-pinned)
- **Aesthetic mandate:** Stylish and elegant (user-pinned)
- **Bundled third-party attribution:** SIL OFL 1.1 fonts (Geist, iA Writer, IBM Plex Mono, EB Garamond, Atkinson Hyperlegible), Typst (Apache-2.0), doom-themes colours (MIT), nucleo-matcher (MPL-2.0), Lucide icons (ISC).

## Evidence on Hand

- Real prebuilt desktop app binary (the release build of `en-app`) and demo Org corpus (`docs/demo/`) for capturing real screenshots (`website/screenshots/`).
- Real release-build benchmarks in `docs/perf.md` (3.7 ms parse of 1.87 MB `.org` file; 0.9 ms caret/scroll frame on 3.5 MB journal; 34 ms cold index of 537 files; 2.4 ms full-text search across 18.7 MB corpus).
- Public release channel: `https://github.com/ezjones/org-mode-zero/releases` with `SHA256SUMS`.
- **Absences (do not fabricate):** No user testimonials, press quotes, download counts, or signed macOS builds exist yet.

## Product Principles

- **Plain text stays sovereign:** never rewrite untouched bytes or lock notes inside a proprietary database.
- **Real Org-mode, zero friction:** Emacs 30.2 accuracy without Emacs installation or dotfiles.
- **Native speed as a given:** viewport-proportional GPUI rendering that stays well under a 16 ms frame budget.
- **Honest pre-release trust:** state the GPL-3.0-or-later licence, unsigned Windows warnings, Linux glibc/Vulkan requirements, and backup advice plainly.
