# Third-party notices

RentnerPDF is MIT-licensed (see [LICENSE](LICENSE)). The npm package `@rentnerkev/pdf` also contains the following third-party files under their own licenses.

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
