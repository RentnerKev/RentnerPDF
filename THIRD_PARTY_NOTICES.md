# Third-party notices

RentnerPDF is MIT-licensed (see [LICENSE](LICENSE)). The npm packages also contain the following third-party material under its own license: the main package `@rentnerkev/pdf` ships the Noto Sans files, and the engine in the native and WebAssembly packages compiles in Tailwind's default theme. Every package ships this file.

## Noto Sans

The default font family (D-21), shipped as unmodified files in `dist/fonts/` (source: `web/src/fonts/`) and registered unless `createEngine({ defaultFont: false })` is used.

| Item      | Value                                                                                                                                                                       |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Files     | `NotoSans-Regular.ttf`, `NotoSans-Bold.ttf`, `NotoSans-Italic.ttf`, `NotoSans-BoldItalic.ttf` (unhinted TTF, version 2.015)                                                 |
| Copyright | Copyright 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic)                                                                                 |
| License   | SIL Open Font License, Version 1.1; full text in `dist/fonts/OFL.txt`                                                                                                       |
| Source    | [notofonts/notofonts.github.io](https://github.com/notofonts/notofonts.github.io) at commit `7a35fe3411ec512a8a0ed9f9e7ace74a24ea3444`, path `fonts/NotoSans/unhinted/ttf/` |
| Integrity | Download URLs and SHA-256 hashes in `dist/fonts/sources.json`; the test suite verifies them                                                                                 |

"Noto" is a trademark of Google LLC. The fonts are bundled unmodified; PDFs embed subsets of them, which the OFL permits for documents created with the fonts.

## Tailwind CSS default theme

`core/crates/rentnerpdf/assets/theme/tailwind-theme.css` is Tailwind CSS v4.3.5's `theme.css`, embedded unchanged in the engine as RentnerPDF's built-in default theme (D-22).

Source: <https://github.com/tailwindlabs/tailwindcss>

```text
MIT License

Copyright (c) Tailwind Labs, Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
