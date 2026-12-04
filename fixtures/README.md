# Shared test fixtures

Inputs used by the Rust tests in `core/`, the TypeScript tests in `web/src/tests` and the text oracle in `core/oracles/text`.

| Path                                | Content                                                                                                                                                                           |
| ----------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ir/`                               | IR documents (JSON) that both sides must accept: the contract between TypeScript and Rust                                                                                         |
| `ir/<name>.assets.json`             | The asset buffers of `ir/<name>.json` in index order, as paths below `fixtures/`; image nodes reference them by `asset`                                                           |
| `images/`                           | Small synthetic images (a four-quadrant pattern with a diagonal stripe) and an SVG chart, made for RentnerPDF; no third-party content                                             |
| `pdf/letterhead.pdf`                | A4 stationery with placeholder company data, rendered with RentnerPDF by `bun scripts/generate-letterhead.tsx`; letterhead tests                                                  |
| `pdf/letterhead-features.pdf`       | A hand-written A4 page with what stationery from other programs uses (clips, dashes, opacity, soft masks, blend modes, shadings, patterns, images, stencil masks, a Type 3 font), written by `bun scripts/generate-letterhead-features.ts`; redraw tests and the standards check |
| `pdf/malformed/`                    | Mutations of `pdf/letterhead.pdf` found by the `letterhead` fuzz target that crashed hayro-syntax 0.7; regression inputs for `tests/letterhead.rs` and seeds of the fuzz target   |
| `zugferd/factur-x.xml`              | Synthetic Factur-X / ZUGFeRD invoice XML (CII, profile EN 16931) with placeholder company data; the ZUGFeRD recipe attaches it and CI validates the PDF with Mustang              |
| `documents/`                        | Output corpus written in JSX in `web/src/tests/corpus` (`bun run fixtures:generate`), with `.assets.json` lists like `ir/`; `s6-*` is the S6 typography corpus                    |
| `channel/<name>.<buffer>`           | The columnar channel (`text`, `ends`, `values`) of a corpus document's data tables, written by `bun run fixtures:generate`                                                        |
| `classname/tailwind-merge.json`     | `tailwind-merge` 3.7.3 output for representative class lists; computed styles must not change with or without `twMerge` (`bun run fixtures:tailwind`)                             |
| `classname/tailwind-classes.txt`    | Every class Tailwind CSS IntelliSense suggests for Tailwind 4.3.5 plus `@rentnerkev/pdf/tailwind.css`, for the coverage test and the support matrix                               |
| `classname/tailwind-variants.txt`   | Every Tailwind 4.3.5 variant with its suggested values, for the coverage test                                                                                                     |
| `themes/corpus.json`                | The corpus theme every corpus engine reads: `themes/rentner-table/theme.css`, `themes/corpus-app.css` (app tokens, dark `:root` and paper `.rentner-pdf` values) and JS overrides |
| `themes/rentner-table/`             | `theme.css` of `@rentnerkev/table` 1.4.2 (MIT) and an excerpt of its `tailwind.css`, with a `package.json` for the `themeFromCssFile()` package import tests                      |
| `themes/tanstack-dummy-styles.css`  | A Tailwind CSS 4 entry for the theme reader tests                                                                                                                                 |
| `text/corpus.json`                  | Text corpus (Latin, German, Arabic, Hebrew, bidi, forced breaks) for the text tests and the Parley oracle                                                                         |
| `fonts/NotoSansHebrew-Regular.ttf`  | Noto Sans Hebrew Regular, SIL Open Font License 1.1 (`fonts/OFL.txt`); test font only                                                                                             |
| `fonts/NotoNaskhArabic-Regular.ttf` | Noto Naskh Arabic Regular, SIL Open Font License 1.1 (`fonts/OFL.txt`); test font only                                                                                            |
| `fonts/NotoSansThai-Regular.ttf`    | Noto Sans Thai Regular, SIL Open Font License 1.1 (`fonts/OFL.txt`); test font only                                                                                               |
| `fonts/*-Subset.*`                  | Subsets of Noto Sans Devanagari and SC, Noto Color Emoji (COLRv1, CBDT) and Open Sans (variable) with the characters the tests use; OFL 1.1 (`fonts/OFL*.txt`); test fonts only   |
| `fonts/malformed/`                  | Mutations of `fonts/NotoSansSC-Subset.otf` by the `font` fuzz target that crashed subsetter 0.2.6; regression inputs for `tests/text/fonts.rs` and fuzz seeds; OFL 1.1            |
| `fonts/sources.json`                | Pinned download URLs, subsetting options and SHA-256 hashes of the test fonts, verified by `web/src/tests/engine/default-fonts.test.ts`                                           |
| `fonts/corpus.json`                 | The user fonts every corpus engine registers (Noto Sans first, then the S6 script, emoji and variable fonts), read by the Rust suites and `web/src/tests/corpus/theme.ts`         |

Tests use Noto Sans from `web/src/fonts`, the default font family the npm package ships, instead of a second copy here.

The images were written once with the png 0.18.1, jpeg-encoder 0.6.1, gif 0.14.2 and image-webp 0.2.4 crates and are part of this repository under its license: `rgb.png` (40 × 20, opaque 8-bit RGB, embedded without decoding), `rgba.png` (20 × 20 with an alpha gradient), `photo.jpg` (32 × 24 baseline JPEG, quality 90), `frames.gif` (16 × 16, two frames) and `lossless.webp` (24 × 12). `chart.svg` is a hand-written 240 × 120 bar chart (gradient, `<use>` references, a text label) for the SVG node; `transforms.svg` turns three squares with the `transform` attribute, a CSS rule and a `style` attribute.
