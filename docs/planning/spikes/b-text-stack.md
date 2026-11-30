# Spike B – Text layout stack

Decision: **D-04 – Text layout stack** ([03 – Technology](../03-technology.md#d-04--text-layout-stack)). Date: 30.11.2026. Status: **Accepted** at the decision gate.

> [!NOTE]
> The spike code was deleted at the Phase 0 decision gate. Code links point to commit [`0ce7af5`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52), where the reproduce steps below still work.

## Question

Which text stack should RentnerPDF use between the document IR and krilla's positioned glyphs?

- **Option C** (preferred hypothesis): `parley_engine` (Parley 0.13, Linebender) for analysis, bidi, itemization, font fallback and shaping, with our own line breaker on top.
- **Option B**: our own pipeline on harfrust, read-fonts/skrifa, `icu_segmenter`, `unicode-bidi` and hypher.

## Setup

| Item              | Value                                                                                                                                                                                                                                                                                                                                                                                          |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Code              | [`core/spikes/text-stack`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/text-stack) (standalone Cargo workspace, not part of the product workspace), font download [`web/spikes/text-stack/fetch-fonts.ts`](https://github.com/RentnerKev/RentnerPDF/blob/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/text-stack/fetch-fonts.ts) |
| Option C          | `parley_engine` 0.13.0 (12.11.2026) with `fontique` 0.13.0, `parlance` 0.1.1; brings harfrust 0.15.0, skrifa 0.49, read-fonts 0.46, `icu_segmenter ~2.3.0` (tilde pin); feature `complex-scripts`                                                                                                                                                                                              |
| Option B          | harfrust 0.16.2 (27.11.2026), read-fonts 0.47.0 / skrifa 0.50.0 (10.11.2026), `icu_segmenter` and `icu_properties` 2.3.0, `unicode-bidi` 0.3.18 (16.12.2024). ICU 2.4.0 (22.10.2026) is current, but Parley's tilde pin allows only one `icu_segmenter` 2.x per Cargo graph, so both options use 2.3 here                                                                                      |
| Shared            | hypher 0.1.8 (English and German patterns); krilla `main` at `e750d27` (the revision Spike D proposes), feature `raster-images`; krilla 0.8.2 from crates.io measured for size as well                                                                                                                                                                                                         |
| Fonts             | Noto Sans, Noto Serif, Noto Naskh Arabic, Noto Sans Hebrew/Devanagari/Thai, Noto Sans CJK SC (subset OTF), Noto Color Emoji (CBDT); all SIL OFL 1.1, pinned to commits and SHA-256-verified by `fetch-fonts.ts`, not committed (about 20 MB)                                                                                                                                                   |
| Toolchain         | Rust 1.99.1 (`core/rust-toolchain.toml`); release profile with LTO and `codegen-units = 1`; WASM profile `wasm-size` additionally `opt-level = "z"`, `panic = "abort"`, `strip = true`                                                                                                                                                                                                         |
| Machine           | Windows 11 Pro, Intel Core i7-1255U (10 cores / 12 threads), 24 GB RAM; benchmarks pinned to one performance core with high priority                                                                                                                                                                                                                                                           |
| Versions verified | crates.io API and GitHub on 30.11.2026; Parley `main` at `2f36b1d` (30.11.2026), krilla `main` at `e750d27` (29.11.2026)                                                                                                                                                                                                                                                                       |

Reproduce:

```bash
bun web/spikes/text-stack/fetch-fonts.ts
cd core/spikes/text-stack
cargo test
cargo run --bin corpus-report                       # comparison table below
cargo run --bin render-corpus                       # ../../target/spikes/text-stack/corpus.pdf
cargo run --release --bin bench                     # throughput
cargo build -p wasm-size --profile wasm-size --target wasm32-unknown-unknown \
  --no-default-features --features own,complex-scripts   # or parley, pdf, …
```

### Prototype design

Both front ends produce the same `ShapedParagraph`: runs (font, size, bidi level, script, metrics), clusters in logical order (byte range in the text, glyph range in paint order, advance, UAX #14 break flag, hanging-space flag) and glyphs (id, advance, offsets). Everything after that is shared and ours in both options:

- Line breaking: breakpoints with a hyphenation hook (`Hyphenator`, implemented with hypher), a greedy breaker, a simplified Knuth–Plass breaker (one fitness class, consecutive-hyphen demerits), and line assembly with UAX #9 L2 reordering.
- Line-granular fragmentation (`fragment::place`/`paginate`) following the D-03 region protocol with orphans and widows; the continuation state is the next line index.
- A krilla adapter that draws lines with `draw_glyphs`, passing every glyph's cluster text range (ToUnicode/ActualText); inserted hyphens map to U+00AD.

The font fallback policy is identical in both: emoji-presentation clusters prefer the emoji font, otherwise the first font of the stack that covers the whole cluster wins. Option C implements it as Parley's `FontSelector` callback, option B per grapheme. Fonts come from memory only (no system fonts), as in WASM.

## Results

### Correctness corpus

`cargo run --bin corpus-report`, 12 pt, greedy and optimal breaking at the given widths:

| Sample                  | Runs C/B | Clusters C/B | Glyphs C/B | Same glyph ids | Width C/B (pt)  | Lines greedy C/B | Lines optimal C/B | Hyphen points (inside a cluster) |
| ----------------------- | -------- | ------------ | ---------- | -------------- | --------------- | ---------------- | ----------------- | -------------------------------- |
| latin-ligatures-kerning | 1/1      | 81/81        | 81/81      | yes            | 483.84/483.84   | 3/3              | 3/3               | 5 (4)                            |
| german-hyphenation      | 1/1      | 178/178      | 178/178    | yes            | 1046.18/1046.18 | 8/8              | 8/8               | 39 (0)                           |
| english-hyphenation     | 1/1      | 143/143      | 143/143    | yes            | 810.37/810.37   | 7/7              | 7/7               | 26 (0)                           |
| arabic                  | 5/5      | 91/91        | 112/112    | yes            | 423.96/423.96   | 3/3              | 3/3               | 0 (0)                            |
| hebrew-mixed            | 15/15    | 83/83        | 83/83      | yes            | 466.62/466.62   | 3/3              | 3/3               | 0 (0)                            |
| bidi-in-ltr             | 14/14    | 103/103      | 105/105    | yes            | 573.56/573.56   | 3/3              | 3/3               | 2 (0)                            |
| devanagari              | 1/1      | 61/63        | 86/86      | yes            | 398.50/398.50   | 3/3              | 2/2               | 0 (0)                            |
| thai                    | 1/1      | 75/75        | 97/97      | yes            | 480.26/480.26   | 4/4              | 4/4               | 0 (0)                            |
| cjk                     | 10/10    | 49/49        | 49/49      | yes            | 586.44/586.44   | 5/5              | 5/5               | 0 (0)                            |
| emoji                   | 15/15    | 66/66        | 66/66      | yes            | 431.40/431.40   | 3/3              | 3/3               | 3 (0)                            |

`cargo test` (18 tests) checks both options for: clusters tile the text; identical glyph ids, widths and line breaks; `ffi`/`ffl`/`ff`/`fi` ligatures as single-glyph clusters; `AV` kerning; Arabic joining forms and RTL base level with LTR digits and Latin; the Hebrew paragraph starting at the right edge; reversed Arabic words inside LTR text; Devanagari conjuncts (`क्ष` as one glyph) and i-matra reordering; Thai dictionary breaks without spaces and no line starting with a combining mark; no CJK line starting with `，`, `。` or `、`; ZWJ family, flag, skin tone, VS16 and keycap sequences as single color glyphs; hyphenated German lines within the width; and krilla accepting runs from both options.

Visual check: [`render-corpus`](https://github.com/RentnerKev/RentnerPDF/blob/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/text-stack/crates/text-stack/src/bin/render-corpus.rs) renders both options side by side through krilla. All samples render correctly in Chromium's PDF viewer, including right-aligned joined Arabic, mixed bidi, conjuncts, Thai, CJK and color emoji.

Text extraction (`pdftotext -enc UTF-8` 4.06): both options extract all samples correctly, ligatures included (`Office`, `official`, `fluffy`), and hyphenated words carry U+00AD. Two findings on the way:

- **Cluster granularity.** `parley_engine` shapes with character-level clusters (combining marks are separate clusters). Passed to krilla unchanged, extraction scrambled marks: `मंे` for `में`, `ृ क` for `कृ`, `เพ่ือ` for `เพื่อ`. Merging Parley's clusters at grapheme starts (`ShapedCluster::is_grapheme_start`) in our adapter fixes it; harfrust's default (`MonotoneGraphemes`) gives grapheme clusters directly. The remaining Devanagari difference (61/63) is grapheme vs. harfrust cluster boundaries and does not change glyphs.
- **Bitmap emoji need krilla's `raster-images` feature.** Without it, CBDT glyphs are silently dropped. With it, krilla writes them as Type 3 glyphs; content-order extraction is correct, but `pdftotext -layout` places them on separate lines. This is a writer topic for D-20, not D-04.

### Line breaking, hyphenation and fragmentation

| Capability                       | Option C (parley_engine)                                                                                                                | Option B (own)                                                                                 |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| Break opportunities (UAX #14)    | From Parley's analysis (ICU4X), per cluster                                                                                             | From `icu_segmenter` directly; Thai/Lao/Khmer/Myanmar need the dictionary data in both         |
| Hyphenation hook                 | Ours, on the shared model                                                                                                               | Same                                                                                           |
| Greedy and optimal breaking      | Ours, on the shared model; identical results                                                                                            | Same                                                                                           |
| Reshaping a line-end fragment    | Not in 0.13 ("in progress"); a `Reshaper` landed on `main` on 23.11.2026 (#908), unreleased. Safe-to-break flags work since 0.13 (#876) | Available: shape the fragment with harfrust and pre/post context, as every run is shaped today |
| Line-granular page fragmentation | Ours; Parley's `Layout` is bypassed                                                                                                     | Same                                                                                           |

Findings:

- **Hyphenation needs reshaping.** 4 of 5 hyphenation points in the Latin sample fall inside ligature clusters (for example `of|fice`, where the point sits inside the `ffi` glyph) and are unusable without reshaping the fragment; the breaker reports and skips them. The German and English samples had none by chance: Noto Sans ligates only `ff` there, and in `Schiff|fahrt` the ligature ends exactly at the hyphenation point. Any text with `ff`/`fi` ligatures across a syllable boundary hits this. Arabic and Indic words split at a line end need the same reshaping (joining forms, conjuncts).
- **Knuth–Plass is independent of the option.** The simplified total-fit breaker is 160 lines on the shared model and produces more even lines than greedy (checked by a test). Production needs fitness classes, looseness, inter-character stretch for CJK/Thai justification and fragment reshaping, all of it on our model in either option.
- **Page fragmentation is independent of the option.** Lines are our objects in both, so the paragraph continuation is a line index and widows/orphans are a few lines of code (`fragment.rs`, tested including guaranteed progress for overlong lines).

### Throughput

`cargo run --release --bin bench`: 1,000 paragraphs, best of 15 passes after a warm-up pass (font data and shape plans cached), process pinned to one performance core. Spread between repeated runs ±2 %; unpinned runs scattered by up to 2× on this hybrid CPU.

| Set                                                                | Phase                                    | Option C | Option B |
| ------------------------------------------------------------------ | ---------------------------------------- | -------- | -------- |
| Business text (German/English invoice paragraphs, ~330 characters) | Analysis + shaping, engine only          | 36.4 ms  | –        |
| Business text                                                      | Analysis + shaping into the shared model | 40 ms    | 45.5 ms  |
| Multi-script corpus (the 10 samples, ~100 characters)              | Analysis + shaping, engine only          | 46.7 ms  | –        |
| Multi-script corpus                                                | Analysis + shaping into the shared model | 50 ms    | 32 ms    |

Breaking only reads the shared model, so it is the same code for both options:

| Set                 | Greedy + hyphenation | Optimal + hyphenation |
| ------------------- | -------------------- | --------------------- |
| Business text       | 23 ms                | 35 ms                 |
| Multi-script corpus | 4.5 ms               | 7 ms                  |

- Both options are in the same range: about 40–45 µs to shape a 330-character paragraph single-threaded (7–8 M characters/s), plus 23–35 µs to break it with hyphenation. Paragraphs are independent, so shaping parallelizes per paragraph.
- Option C is ~12 % faster on Latin text; option B is ~35 % faster on multi-script text. Not profiled; the likely causes are in our glue code (a script-name lookup per character in B, a charmap coverage check per cluster in C's `FontSelector`), so both gaps can probably be closed. Throughput does not decide D-04.
- Breaking was not profiled either; hyphenation (lowercasing and a pattern lookup per word) is the obvious candidate for a per-word cache in Phase 1.

### WebAssembly size

`wasm32-unknown-unknown`, profile `wasm-size`, raw rustc output (no `wasm-opt`, wasm-bindgen glue not post-processed), gzip `-9`. Every configuration contains the baseline (hypher patterns for two languages, the breaker, wasm-bindgen).

| Configuration                                    | Raw         | gzip        |
| ------------------------------------------------ | ----------- | ----------- |
| Baseline                                         | 0.30 MB     | 0.20 MB     |
| B, without dictionaries                          | 1.34 MB     | 0.56 MB     |
| B, with line-break dictionaries                  | 3.13 MB     | 1.43 MB     |
| C, without `complex-scripts`                     | 1.51 MB     | 0.61 MB     |
| C, with `complex-scripts`                        | 5.29 MB     | 3.04 MB     |
| B with dictionaries + ICU word segmenter (probe) | 5.15 MB     | 2.99 MB     |
| krilla 0.8.2 alone                               | 2.02 MB     | 0.73 MB     |
| B + krilla 0.8.2                                 | 4.83 MB     | 1.95 MB     |
| C + krilla 0.8.2                                 | 6.99 MB     | 3.56 MB     |
| krilla `main` `e750d27` alone                    | 2.63 MB     | 0.90 MB     |
| **B + krilla `main`**                            | **5.44 MB** | **2.12 MB** |
| **C + krilla `main`**                            | **7.61 MB** | **3.73 MB** |

- Without dictionaries, C costs 0.18 MB more than B (parley_data/parley_emoji tables, `icu_normalizer`, fontique).
- Correct Thai, Lao, Khmer and Myanmar line breaking needs ICU dictionaries in both options. Parley's `complex-scripts` feature also enables dictionary **word** segmentation (`WordSegmenter::new_dictionary`), which adds the Chinese/Japanese word dictionary. The probe confirms it: adding that segmenter to B brings B to within 0.14 MB of C. A PDF engine needs line breaks, not word boundaries, so this is about 2 MB raw / 1.6 MB gzip of data we would ship without using it. Parley's `DictionaryProvider` can load dictionaries at runtime instead (a mitigation for C); B can make dictionaries an optional data package the same way.
- krilla and the text stack share almost no code: the combined sizes are the sums of the parts.

Code attribution in the combined builds (unstripped build with v0 symbol mangling, function bodies only, attributed to the defining crate):

| Crate                                | B + krilla `main` | C + krilla `main` |
| ------------------------------------ | ----------------- | ----------------- |
| read-fonts 0.41 (krilla)             | 368 KB            | 368 KB            |
| read-fonts 0.39 (krilla → subsetter) | 297 KB            | 297 KB            |
| skrifa 0.44 (krilla)                 | 303 KB            | 303 KB            |
| skrifa 0.42 (krilla → subsetter)     | 234 KB            | 234 KB            |
| read-fonts 0.47 (B) / 0.46 (C)       | 354 KB            | 389 KB            |
| harfrust 0.16.2 (B) / 0.15.0 (C)     | 334 KB            | 312 KB            |
| parley_engine + fontique + parlance  | –                 | 64 KB             |
| unicode-bidi                         | 24 KB             | –                 |
| All code / data section              | 2.93 MB / 2.46 MB | 3.02 MB / 4.54 MB |

- Three read-fonts and two skrifa copies end up in the binary with either option; fontations code is about half of all code. Two of the copies come from krilla itself (krilla `main` uses skrifa 0.44, its `subsetter` 0.2.6 still uses skrifa 0.42; krilla 0.8.2 used 0.42 throughout).
- **Version alignment is only possible with option B.** harfrust 0.12 (03.07.2026) uses read-fonts 0.41, the same as krilla `main`; option B could pin it and save up to ~0.35 MB of duplicated parsing code, at the cost of lagging behind harfrust. Option C inherits Parley's versions: fontations and even `icu_segmenter` (tilde pin `~2.3.0`, which forces the whole Cargo graph to ICU 2.3).

### Dependencies, licenses, MSRV

| Item                           | Option C                                                                                                                                          | Option B                                 |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| Crates (normal, wasm32 target) | 51                                                                                                                                                | 42                                       |
| Only in this option            | parley_engine, fontique, parlance, parley_data, parley_emoji, linebender_resource_handle, hashbrown, icu_normalizer(+data), memmap2 (native only) | unicode-bidi                             |
| Licenses                       | MIT, Apache-2.0, Unicode-3.0, Zlib (all dual/permissive); parley_emoji is MIT only                                                                | MIT, Apache-2.0, Unicode-3.0, Zlib       |
| MSRV                           | 1.88 (0.13); Parley `main` 1.96                                                                                                                   | 1.88 (ICU); harfrust and fontations 1.85 |

Both stay within the `cargo-deny` allow list; krilla adds BSD-2/3-Clause, Unlicense-or-MIT and BSL-1.0-or-Apache options, also allowed. hypher's per-language pattern licenses still need the review noted in 03 – Technology. The pinned toolchain (1.99.1) satisfies both options and krilla (1.92).

### API churn

| Item                      | Option C                                                                                                                                                                                                                                                              | Option B                                                                                                                                                                                                           |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Adapter size in the spike | 280 lines                                                                                                                                                                                                                                                             | 453 lines (304 shaping/itemization, 149 analysis)                                                                                                                                                                  |
| External API surface used | ~25 types from parley_engine, fontique and parlance: `Analyzer`, `Analysis*`, `Shaper::shape_text`, `Item`, `ShapeOptions`, `FontSelector`, `Segment`, `CharCluster`, `FontInstance*`, `ShapedText`/`ShapedSlice`/`ShapedCluster`/`ShapedRun`, …                      | ~16 types from 6 crates: harfrust `Font`/`ShaperFont`/`ShapePlan`/`Buffer`/`shape`, read-fonts charmap, skrifa metrics, 3 ICU types, `unicode_bidi::BidiInfo`                                                      |
| Release history           | `parley_engine` first released in 0.12 (09.10.2026) "for typesetters implementing their own line-breaking algorithms"; 0.13 (12.11.2026) listed 8 breaking engine changes; `main` since then: reshaping, `Synthesis` moved to parlance, fontique decoupled, MSRV 1.96 | harfrust 0.15 → 0.16 (12.11.2026) replaced its core API (one `Buffer`, fonts from the read-fonts model); 3 patch releases since. skrifa/read-fonts break monthly. ICU4X 2.x and unicode-bidi 0.3 are semver-stable |
| Exposure                  | Every Parley release touches the adapter; upstream release lag blocks fixes (reshaping today)                                                                                                                                                                         | harfrust and fontations upgrades touch the adapter; we choose when                                                                                                                                                 |

Both need the D-04 rule from 03 – Technology: one internal module per external crate, no third-party type in the shared model. The spike shows that seam works: switching between the options changes only the front-end module.

### takumi-pdf and Parley

takumi (HTML/CSS to image and PDF) removed Parley and `parley_engine` on 19.10.2026 (takumi-core 0.31.0) in favor of a port of Chromium Blink's inline layout ([#2022](https://github.com/kane50613/takumi/pull/2022), [#2024](https://github.com/kane50613/takumi/pull/2024), [#2029](https://github.com/kane50613/takumi/pull/2029); tracking issue [#2001](https://github.com/kane50613/takumi/issues/2001)). Stated reasons, from the PR descriptions:

| takumi's reason                                                                                                                                                                                                             | Applies to RentnerPDF?                                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Parley's types "cannot answer the safe-break and partial-range queries" a Blink-style line breaker needs ([#1997](https://github.com/kane50613/takumi/pull/1997))                                                           | Partly. `parley_engine` 0.13 added working safe-to-break flags (#876) after takumi left; reshaping of partial ranges is still unreleased. Our breaker needs exactly these queries |
| Line breaking must follow Blink's trailing space and overflow rules ([#2009](https://github.com/kane50613/takumi/pull/2009))                                                                                                | No. We do not emulate a browser; the breaker is ours in both options                                                                                                              |
| Font fallback per grapheme vs. Blink's font-by-font shaping ([#2000](https://github.com/kane50613/takumi/pull/2000)), fontique's face matching differs from Chrome ([#2023](https://github.com/kane50613/takumi/pull/2023)) | No (browser fidelity). We control the fallback policy in both options                                                                                                             |
| parley_engine analyzed the whole text per paragraph and pulled in fontique, parlance, parley_data, parley_emoji, `icu_normalizer`; removing it saved 66 KB of WASM (#2029)                                                  | Yes, in a larger form: see the WASM section (0.18 MB without dictionaries, ~2 MB with `complex-scripts`)                                                                          |
| Upstream release lag: a Parley fix merged on 08.09.2026 shipped only in 0.12 on 09.10.2026, so takumi carried a vendored patch ([#1782](https://github.com/kane50613/takumi/issues/1782))                                   | Yes: reshaping is merged but unreleased today                                                                                                                                     |

takumi also replaced LGPL-licensed Blink parts with ICU4X instead of porting them; it still has no hyphenation dictionaries (`hyphens: auto` behaves like `manual`) and paginated between lines already while it used Parley. So pagination and hyphenation were not takumi's reasons, and its main motivation (Blink fidelity) does not apply to us; its API, size and release-lag reasons do.

## Findings

1. **Correctness is equal.** On the corpus, both options produce identical glyphs, advances and line breaks, and render and extract correctly in a real PDF. The difficult shaping work happens in harfrust in both options.
2. **The PDF-specific parts are ours either way.** Line breaking, hyphenation, Knuth–Plass, fragmentation, cluster-to-text mapping and the krilla adapter sit on our own model in both options. Parley's value for us is analysis, itemization and the fallback callback, which the spike rebuilt in about 450 lines on mature crates (ICU4X, unicode-bidi, harfrust).
3. **Parley's model targets editors.** Character-level clusters needed a grapheme merge for correct text extraction; `complex-scripts` ships word dictionaries a typesetter does not need; reshaping for line-end fragments is not released.
4. **Option C costs WASM size and version control.** +2.2 MB raw / +1.6 MB gzip with complex scripts (with or without krilla), and Parley dictates the fontations and ICU versions for the whole graph. Option B can align with krilla's font crates and choose its ICU data.
5. **Both carry API churn.** `parley_engine` is seven weeks old with breaking changes in every release; harfrust just rewrote its API. B's churn is concentrated in harfrust/fontations, which krilla and Parley track as well.
6. **Throughput is not a differentiator** (same order of magnitude, each faster on one set).

## Recommendation

**Option B: own text pipeline** on harfrust + read-fonts/skrifa + `icu_segmenter`/`icu_properties` + `unicode-bidi` + hypher, with our own line breaker, hyphenation, Knuth–Plass and fragmentation on a RentnerPDF-owned shaped-paragraph model. This does **not** confirm the preferred hypothesis C. Reasons:

- Full control over what a PDF engine needs and Parley does not provide yet: grapheme clusters for ActualText/ToUnicode and tagging, reshaping of line-end fragments for hyphenation and cursive scripts, and choice of ICU data.
- Smaller WASM: 5.44 MB raw / 2.12 MB gzip with krilla `main` vs. 7.61 MB / 3.73 MB, and the option to align font crate versions with krilla.
- Fewer dependencies (42 vs. 51) and no exposure to a seven-week-old engine API or its release lag.
- The extra code is small and testable (about 450 lines in the prototype; estimated 1,000–1,500 lines in production including the edge cases below).

Keep option C as a reference: run `parley_engine` as a differential test oracle on the shared corpus in a **separate** test workspace (like this spike). It must not be a dev-dependency of the product workspace, because its `icu_segmenter ~2.3.0` pin would constrain the product's ICU version. Revisit C if Parley releases reshaping and its engine API settles, or if B's analysis edge cases prove costly; the shared model keeps a switch limited to the front-end module.

## Risks and mitigations

| Risk                                                                                                                                                                                                                                                                                                                                                      | Mitigation                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| B must handle edge cases Parley already covers: normalization-aware coverage (Parley's `calculate_coverage` tries NFC/NFD), UAX #24 paired brackets, full UTS #51 sequences including U+FE0E text presentation, multiple bidi paragraphs, isolates and rule L1, default-ignorables, inline objects (U+FFFC), tabs, letter-spacing, CJK strictness options | Port the behavior case by case with tests; Parley as differential oracle; extend the corpus with bidi controls and normalization cases                |
| harfrust and fontations break their APIs monthly                                                                                                                                                                                                                                                                                                          | One internal module each, scheduled upgrades with the visual and corpus suite; align versions with krilla where possible                              |
| WASM size: ICU dictionaries (~1.8 MB raw) and duplicated fontations (three read-fonts copies)                                                                                                                                                                                                                                                             | Dictionaries as an optional data package or feature; upstream alignment of krilla's subsetter (D-20 follow-up); `wasm-opt` and size budget in Phase 4 |
| Reshaping at line ends is new code (context handling, safe-to-break)                                                                                                                                                                                                                                                                                      | Use harfrust's `unsafe_to_break`/`unsafe_to_concat` flags to bound reshaping; corpus cases for ligatures, Arabic and Indic fragments                  |
| The fallback policy is simple (first covering font in the stack)                                                                                                                                                                                                                                                                                          | Per-script fallback lists and language-aware CJK font selection in the Phase 1 font registry                                                          |

## Follow-ups

- Phase 1: promote the shared model, breaker and fragmenter into `text/` and `layout/` of the `rentnerpdf` crate deliberately (not this prototype code verbatim); add the edge cases above, a per-word hyphenation cache, reshaping and a bounded shape-plan cache.
- D-20: report the bitmap-emoji Type 3 extraction layout and the subsetter's skrifa 0.42 duplicate upstream; keep `raster-images` enabled for color emoji.
- D-21: hypher pattern license review before release; decide which hyphenation languages ship by default.
- Done at the decision gate: the spike code was deleted. Phase 1 builds the differential test workspace against the product text module.
