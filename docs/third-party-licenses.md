# Third-party licences

Org Mode Zero is GPL-3.0-or-later (`LICENSE`). Every dependency must be GPL-3-compatible. Checked with
`cargo metadata --locked` over the whole lockfile (all targets, Windows and macOS dependencies
included): 0 crates are incompatible.

## Crates (by licence expression)

| Licence expression (as declared) | Crates |
|---|---|
| MIT OR Apache-2.0 (also spelled `Apache-2.0 OR MIT`, `MIT/Apache-2.0`) | 580 |
| MIT | 200 |
| Apache-2.0 | 65 |
| Unicode-3.0 (alone or with MIT OR Apache-2.0) | 29 |
| BSD-2-Clause / BSD-3-Clause (alone or dual) | about 23 |
| Zlib (alone or in an OR with MIT / Apache-2.0) | about 34 |
| Unlicense OR MIT | 12 |
| ISC (alone or in an OR; `ring` is Apache-2.0 AND ISC) | about 10 |
| MPL-2.0 | 4 |
| CC0-1.0, 0BSD, BSL-1.0, MIT-0 (alone or in an OR) | about 14 |
| Apache-2.0 WITH LLVM-exception | 2 |

Notes on the less common ones:

- Apache-2.0-only (65 crates) is compatible with GPL-3.0 (not with GPL-2.0-only).
- MPL-2.0 (4 crates, including `nucleo-matcher`; text in `crates/en-app/licenses/`) is file-level copyleft
  and compatible with GPL-3.0 (MPL-2.0 section 3.3).
- `r-efi` offers MIT OR Apache-2.0 OR LGPL-2.1-or-later; `self_cell` offers Apache-2.0 OR GPL-2.0-only.
  Both are OR choices, so the MIT/Apache-2.0 option is used. Neither forces GPL-2.0-only.
- `libfuzzer-sys` (MIT OR Apache-2.0, AND NCSA) is a fuzzing helper, not shipped in the app.
- `encoding_rs` (Apache-2.0 OR MIT, AND BSD-3-Clause) is fine.

No GPL-2.0-only, SSPL, proprietary, or licence-less crate was found.

## Bundled files

| Asset | Licence | Text |
|---|---|---|
| Doom theme colours | MIT | `crates/en-app/licenses/doom-themes-MIT.txt` |
| Geist, Geist Mono | OFL-1.1 | `crates/en-app/licenses/Geist-OFL.txt` |
| iA Writer Quattro S / Mono S | OFL-1.1 | `OFL-iAWriter.txt` |
| Atkinson Hyperlegible, EB Garamond, IBM Plex Mono | OFL-1.1 | `OFL-AtkinsonHyperlegible.txt`, `OFL-EBGaramond.txt`, `OFL-IBMPlexMono.txt` |
| Typst (embedded) | Apache-2.0 | `typst-Apache-2.0.txt` |
| nucleo-matcher | MPL-2.0 | `nucleo-matcher-MPL-2.0.txt` |

OFL fonts may be bundled with GPL software. Rerun the metadata check when `Cargo.lock` changes.
