# Spike report

Phase 0 of the [first-build plan](plans/2026-12-24-first-build.md), 2026-12-24. Every claim was run unless it is marked *inferred* or *unverified*. The parity and data-safety audit is in [parity.md](parity.md).

## What was decided

| Question | Answer |
|---|---|
| GPUI 0.3 or 0.2.2? | **0.3.0.** Same test results as on 0.2.2, so the plan's rule applies. The Rust pin moves to 1.101.0. |
| Can PDFium read highlights as the plugin does? | **Yes**, through its raw bindings and with PDF.js's rules ported. |
| Which engine for citations? | **citeproc-js**, the plugin's own, in QuickJS. This report first chose hayagriva for its licence; the owner corrected that. The CPAL allows this use, see `docs/exceptions.md`. |

Not covered here: a run on a real Mac, PDFs highlighted in the real Preview and Android apps, and the plan's keystroke budgets measured in a real window.

## Task 2: GPUI 0.3 trial

**Result: it passes. Start phase 1 on GPUI 0.3.0.** Labels: *verified* = I ran it or read it in the named source; *inferred* = reasoned from code; *unverified* = not checked.

### Do this before applying the patch

1. **Move the Rust pin.** `rust-toolchain.toml` says 1.97.0. `gpui-macros` 0.3.0 calls `str::trim_prefix`, which is still unstable there, and the build stops with E0658 (*verified*). It became stable in **1.100.0** (*verified* in the Rust source at tags 1.98 to 1.101). I built with 1.101.0, the current stable. I did not build with 1.100.0 itself.
2. **Apply the patch.** `gpui03.patch` applies with `git apply -p1` to a clean v0.4.9 clone and gives a tree identical to mine (*verified*). It uses Bref's original paths, so apply it before the files move, or remap the paths.

I installed 1.101.0 only under `rustup`. The shared toolchains are unchanged. To rebuild, run `. env.sh`.

### What was reached

- gpui 0.2.2 to **0.3.0**, plus **gpui_platform 0.3.0** with features `font-kit`, `wayland`, `x11`.
- 79 files changed: 48 app source files (234 lines added, 216 removed), 27 test files, `Cargo.toml`, `Cargo.lock`, `ARCHITECTURE.md`, `CONTRIBUTING.md`.
- `Cargo.lock` was resolved from Bref's lock, with no global `cargo update`. It goes from 710 to 738 packages.

### Tests

| Linux, debug build, run as root | Passed | Failed | Ignored |
|---|---|---|---|
| Before: 0.2.2, prebuilt test binary | 568 | 3 | 17 |
| After: 0.3.0, main suite | 568 | 3 (same three) | 17 |
| After: 0.3.0, `tests/mcp.rs` | 2 | 0 | 0 |

I did not run `tests/mcp.rs` on 0.2.2.

**The three failures come from this machine, not from GPUI.** The tests rely on read-only folders, which root ignores. All three pass on both versions when run as user `nobody` (*verified*):
- `an_unreadable_folder_does_not_hide_the_rest`
- `copies_never_replace_an_occupied_name`
- `an_outside_write_while_typing_is_merged`

The first 0.3 run had seven more failures. Two led to app fixes; five were test assumptions.

**App fixes**
- **Enter no longer pressed a focused icon button.** GPUI 0.3 fires a keyboard click only if the element saw the key go down, and Bref's no-op `Press` action swallowed it. `keymap::install` now binds `Press` to `gpui::NoAction`.
- **`.SystemUIFont` left the font list.** A saved setting using it would have been ignored. `init_fonts` adds it back.

**Tests I edited**
- Four tests (`formatting_journey`, `the_palette_and_the_menu_keep_their_rows`, `panes_split_move_resize_and_come_back`, `empty_page`) read positions of elements no longer on screen. 0.2.2 kept them between frames; 0.3 clears them.
- One test (`sharing_empty_drafts_and_pending_dialogs`) expected `Some("")` for an empty clipboard. 0.3 returns `None`.
- **Please review `floating.rs`.** The palette loop now stops at the first row that is not a note row, and requires at least one. The old check for later rows was passing on leftover positions.

### Beyond the suite

- **Real window (*verified*, X11 under Xvfb, software Vulkan):** the app opened, the palette worked, a note opened, and typed text was saved to disk. Side by side with 0.2.2 it looks the same, except that dark specks at table corners are gone: `gui/cmp.png`.
- **macOS: type-check only (*verified*).** App and tests type-check for `aarch64-apple-darwin`, with `runtime_shaders` and a placeholder shader file. Linking, Metal shaders and running are *unverified*.
- **Wayland and Windows:** not tested.
- **Memory** of the debug app in one session each: 224 MB on 0.3, 189 MB on 0.2.2.

#### Speed

Both builds used Rust 1.101.0 in release mode with LTO off, on a busy shared machine. GPUI's test platform does no real text shaping or drawing, so these are not the plan's budget numbers.

| Benchmark | 0.2.2 | 0.3.0 |
|---|---|---|
| 300 keystrokes, 5,000-line note (4 runs) | 489 to 624 ms | 506 to 546 ms |
| Board frame, median (2 runs) | 134, 135 ms | 19, 20 ms |
| Keystroke with 100 tabs (2 runs) | 6.7, 5.7 ms | 2.6, 2.5 ms |
| 20,000 notes, startup (2 runs) | 900, 676 ms | 644, 866 ms |

I saw no consistent slowdown. Other figures were within the noise.

### API and behaviour changes to know

- **Startup:** `Application::new()` is gone; use `gpui_platform::application()`. `open_window` returns a `Task`, so a new `show()` helper waits for the window, then activates the app.
- **Focus:** `window.focus`, `focus_next` and `focus_prev` take `cx`. This was most of the edit.
- **Keys:** `Modifiers::secondary` and `secondary_key` take `cx`. `Keystroke::parse` takes only static strings and rejects `secondary-`; use `parse_with_os`.
- **Keyboard layouts:** `KeyBinding::load` now uses the platform's real keyboard mapper, where Bref passed a dummy one. *Inferred:* shortcuts could differ on some non-US layouts. Check this on a Mac.
- **Painting:** text `paint` takes an alignment and width, `paint_image` a second rectangle, `paint_svg` optional data. `ScrollWheelEvent` is now `ScrollEvent`.
- **Accessibility:** new, through AccessKit on macOS, Windows and Linux. Elements accept `.role()`, `.aria_label()` and `.on_a11y_action()`. Bref sets none yet, so this is available but not used.
- **Test platform:** `HeadlessAppContext` accepts a real text system and can capture screenshots, which could serve visual tests. I did not try it.
- **Text system:** on Linux it is cosmic-text 0.19 with swash, drawn through wgpu (blade is gone).
- **Variable fonts:** still no support that I found. There is no variation setting in the GPUI, Linux or Apple text code I searched, and the Linux glyph code passes none (*inferred from source*, not tested with a font). Keep bundling static font files.

### Licences

- **No package is GPL, LGPL or AGPL only** (*verified* from `cargo metadata`, all platforms). Two offer a permissive choice: `self_cell` (Apache-2.0 or GPL-2.0) and `r-efi` (MIT, Apache-2.0 or LGPL).
- I ran `cargo deny` 0.19.0 (licences and sources) with a copy of the Stacks `deny.toml`. **It fails on both versions, only because of CC0-1.0.** On 0.3 that is `notify` 7 and `tiny-keccak`; on 0.2.2 also `hexf-parse`. The upgrade removes one problem and adds none. CC0-1.0 needs a decision in `deny.toml` either way.


### Recommendation

The rule says: if the suite passes inside two days, phase 1 starts on 0.3. It does, so **go with 0.3.0**. Bump the Rust pin in the same commit. Before relying on it for release, run the app on a real Mac and check launch, shortcuts on a non-US layout, and Enter on a focused button.

## Task 3: PDFium and CSL checks

Everything is in a scratch folder that is not kept. I changed nothing in `this repository` or the reference repositories. Claims are **verified** (I ran it) unless marked *inferred* or *unverified*.

### Result

| Check | Rule in the plan | Result |
|---|---|---|
| PDFium | quads, colour, note and page for every highlight | **Pass**, with conditions |
| CSL, hayagriva as shipped | every expected string matches | **Fail**: 10 of 12 |
| CSL, hayagriva plus a small wrapper | same | 12 of 12, but weak on wider data |
| CSL, citeproc-js in a Rust JS engine | same, with an allowed licence | 39 of 39 cases, **licence not allowed** |

**Decision:** PDFium through raw bindings. citeproc-js in QuickJS, with the owner's approval of its licence, in place of the hayagriva this section first recommended. The 13 s it took to load the Chicago style came from sort macros written out at every call; built once, it loads in 0.3 s. On 2,839 cases (the 39 and 800 here, and 2,000 more) its text and HTML are identical to the plugin's.

### (a) PDFium library

- Source: `bblanchon/pdfium-binaries`, tag `chromium/8179` (160.0.8179.0), asset `pdfium-linux-x64.tgz`.
- Archive sha256: `b4766a6bf2856efbcc6c3cc7d6ae9022bdc6bb36ddc1acdd92d1f1873f773f4b`
- `libpdfium.so` sha256: `2132a56ef078b6f27ba38849ac7ea13cac80f808e9f054dc5a8450075397a393`, 8.3 MB, no V8 or XFA.
- I chose 8179 because it is what pdfium-render 0.9.8 calls `pdfium_latest`.
- Licence: the packaging is MIT. PDFium and its bundled libraries have their own texts in the archive's `licenses/` folder, and those must go in NOTICE. I did not read every one line by line.
- pdfium-render 0.9.8 is MIT OR Apache-2.0. Dynamic binding works.

### (b) Fixtures

**These PDFs are generated by a script. They were not made by Preview or by any Android reader**, and their metadata says so. Tools: reportlab and pypdf (both BSD). Text: Darwin 1859 and Thoreau 1854. The script gives identical files on repeat runs.

| File | Mimics |
|---|---|
| `mimic-macos-preview-yellow.pdf` | 3 plain yellow highlights with appearance streams |
| `mimic-android-reader.pdf` | 2 pages, other quad corner orders, no `/Contents`, modified dates |
| `mimic-notes-colours-page-break.pdf` | notes, several colours, page-break highlight, hyphenated line ends, underline, strikeout, sticky note |
| `extra-edge-cases.pdf` | extra, not requested: awkward PDF.js rules |

Files exported from the real apps are still needed for the acceptance test.

### (c) Expected output

- The plugin's real `Extractor` ran on each file, in the plugin's own mock vault with default settings.
- Obsidian 1.16.2 bundles PDF.js **5.3.34**, which is not on npm. I read that build out of Obsidian's package and ran it. It is proprietary packaging, so do not redistribute the copy in `dl/`.
- All four `.expected.md` files are byte-identical across PDF.js 4.10.38 (the plugin's lockfile), 5.3.31 and Obsidian's own 5.3.34.
- The raw text item records differ somewhere between 4.10.38 and 5.3.34. The extracted annotations do not. I did not look into which field.
- The saved `.input.json` files come from 4.10.38.

### (d) PDFium against PDF.js

| Fixture | Final markdown | Text items |
|---|---|---|
| Preview style | byte-identical | 9 of 9 the same |
| Android style | byte-identical | 9 of 9 the same |
| Notes and colours | byte-identical | 32 of 32 the same |
| Extra edge cases | 2 lines differ (colour label only) | 22 of 22 the same |

**Wider check** on PDF.js's own test PDFs (1,134 files):
- 1,093 files compared. PDFium refused 4 (3 format errors, 1 password). The other 37 failed or timed out on the PDF.js side. PDFium did not crash.
- 1,905 pages: 1,471 have identical text items, 1,634 have the same words, and 1,725 are the same ignoring white space.
- 64 files have annotations (187 in total): **62 give byte-identical output**. Only 83 of the 187 carry extracted text, so this tests text less than the count suggests.
- `issue14046.pdf` differs: Hebrew, right to left, which is not ported.
- `issue20504.pdf` differs: 2 of 5 free-text notes get another block ID, with everything else the same. *Inferred:* a coordinate rounding tie, since PDFium uses 32-bit numbers. An ID change matters because re-extraction matches on it.

#### Every difference, and what byte parity needs

| # | Difference | What to do |
|---|---|---|
| 1 | `FPDFAnnot_GetColor` refuses annotations that have an appearance stream | Remove `/AP` in the in-memory copy, then read. Works. |
| 2 | **pdfium-render's `stroke_color()` / `fill_color()` crash.** On the Preview-style file they segfaulted (exit 139): the code casts an annotation handle to a page-object handle | Never call them. Use raw bindings. Worth reporting upstream. |
| 3 | PDFium truncates colours, PDF.js rounds, so values can be 1 lower | The colour name changed in under 1% of 300,000 random colours, and for none of the 8 Zotero palette colours tested. |
| 4 | No `/C`: PDFium returns a default, PDF.js returns null | Check `HasKey("C")`. |
| 5 | Empty `/C []` looks black in PDFium, null in PDF.js | Needs the raw dictionary. A second parser such as lopdf (MIT) is a suggestion, *unverified*. |
| 6 | CMYK converts differently (cyan against blue in the edge fixture) | Same as 5. |
| 7 | Quad corners: PDFium keeps file order, PDF.js normalises | Use the min/max box. No effect on output. |
| 8 | PDF.js drops markup without valid quads, and NoView annotations, but keeps Hidden ones | Copy the rule. |
| 9 | `/RT /Group` replies take the parent's note and colour in PDF.js | Copy the rule. |
| 10 | Sticky note without `/AP`: PDF.js uses a 22 pt icon box, which feeds the block ID | Copy the rule. |
| 11 | Popups are listed last by PDF.js | No effect; the plugin ignores them. |
| 12 | IDs are object numbers in PDF.js, indexes in PDFium | Link replies by annotation index. |
| 13 | A missing page label is null in PDF.js, empty in PDFium | Treat empty as none. |
| 14 | PDFium gives characters, not text items | Port PDF.js's item splitting. Done in `segment.rs`. |
| 15 | PDFium adds its own spaces and line breaks, and reports a line-end hyphen as U+0002 | Drop generated characters; map U+0002 to `-`. |
| 16 | Ligatures and character widths | Merge ligatures, then normalise; use the smaller of the font advance and the loose box. |

Author, modified date and name are all readable, but **`annotations.ts` does not read them**, so they do not affect parity.

**Known gaps:** right-to-left text, vertical writing, and fonts with no usable Unicode map.

### (e) CSL

#### hayagriva 0.10.1 as shipped

The plugin's Chicago style and locale both load. `csl.test.ts` is the only one of the three test files that asserts formatted strings. For the other two I used the plugin's own citeproc-js output as the reference.

| Source | As shipped | With wrapper |
|---|---|---|
| `csl.test.ts` (asserted) | 10 of 12 | **12 of 12** |
| `citation.test.ts` | 17 of 20 | 20 of 20 |
| `bibliography.test.ts` | 5 of 7 | 5 of 7 |
| Total | 32 of 39 | 37 of 39 |

Mismatches as shipped:

1. `(see 1989, chap. 3)` came out as `see 1989`. Asserted.
2. `(Smith 2001a, 2001b)` came out as `(Smith 2001a; 2001b)`. Asserted.
3. Editor-only book: wanted `March, Jo, ed. 1999.`, got `J. March. 1999.`
4. Its citation: wanted `(March 1999)`, got `(J. March 1999)`.
5. A straight apostrophe was not curled.
6. and 7. One contrived title, counted twice: `{done}` became `{Done}`, and `A_b` became `a_b`. Still open with the wrapper.

The wrapper (`FIX=1`) edits the parsed style, curls apostrophes, and composes prefix and suppress-author itself. One limit remains: a cluster that mixes a repeated author with other authors still gets a wrong delimiter.

HTML markup also differs in form (`<span style>` and links against `<i>`), so the app should write its own.

#### Wider check: the test strings flatter hayagriva

I made 400 invented references across the plugin's item types, with random missing fields, and rendered each both ways.

| | As shipped | With wrapper |
|---|---|---|
| All 800 | 556 | 574 |
| Bibliography | not split out | 217 of 400 |
| Citations | not split out | 357 of 400 |

The 226 remaining mismatches by cause (a line can have more than one):

| Lines | Cause |
|---|---|
| 60 | `d'hiver` title-cased to `D'hiver` |
| 56 | extra full stop after `?` or `!` |
| 49 | encyclopedia entries take another branch of the style |
| 47 | stray comma before a full stop (`Chicago,.`) |
| 34 | inner quotes not turned to single quotes |
| 10 | `released` capitalised |
| 2 | space before the page colon |
| 23 | other, including names run together when an entry has editors and a translator but no author |

These references are synthetic, so the rate is not a forecast for a real library. The causes are ordinary, though: a title ending in `?` is common. In a few cases citeproc-js's own output looks odd too.

#### Fallback: citeproc-js in a Rust engine

Both engines ran and matched 39 of 39.

| | rquickjs 0.15.0 | boa_engine 0.22.0 |
|---|---|---|
| Crate licence | MIT | Unlicense OR MIT |
| All 39 cases | 24.5 to 26.5 s | 168 s |
| Test program size | 1.9 MB | 16.7 MB |

- In rquickjs, building one engine with the plugin's compact Chicago style took **13.2 s** (Node: 1.6 s). After that a citation took 17 ms. I did not try to speed this up.
- hayagriva ran the same 39 cases in 0.07 s in total.

**Licence.** `package.json` says `CPAL-1.0 OR AGPL-1.0`; the LICENSE file says CPAL v1 or later, or AGPL v3 or later. The plugin's NOTICE.md says Stacks uses it under the CPAL. Neither is in the allow-list (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, MPL-2.0), and an MIT engine crate does not change that. **Not acceptable** without an owner-approved exception.

#### Decision

Use hayagriva with the wrapper. Fix upstream first: punctuation after `?`/`!`, the stray comma, inner quotes, and name inheritance inside `<substitute>`. Until then the app should not claim its bibliographies match the plugin's. Confidence: high on the licence point, medium that hayagriva is good enough for daily use.

### For the main build

- **`cargo deny` will fail on hayagriva as configured.** It pulls in `roman-numerals-rs` 3.1.0, licensed `0BSD OR CC0-1.0`, and neither is allowed for that crate. It needs a per-crate exception like the CC0 ones already in `deny.toml`. I read this from the licence list and did not run `cargo deny`.
- The CSL style and locale files are CC BY-SA 3.0. They are data, not a crate, but need a NOTICE entry.

### Questions for the owner (after the base app)

1. Is a bibliography that is close to the plugin's, but not identical, acceptable for the first release?
2. If not, would you accept citeproc-js under the CPAL as an exception to "MIT only"?
3. Can you supply a few PDFs highlighted in real Preview and a real Android reader?
