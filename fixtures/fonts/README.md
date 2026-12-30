# Test fonts

The tests and the benchmarks use these fonts. No npm package contains them.

`sources.json` holds the sources, the subsetting command and the SHA-256 hashes, which the test suite verifies. The subsets keep the original font names and the characters the tests need. The license files are next to the fonts.

| File                                                                                    | Font                                              | Copyright                                    | License file                                             |
| --------------------------------------------------------------------------------------- | ------------------------------------------------- | -------------------------------------------- | -------------------------------------------------------- |
| `NotoNaskhArabic-Regular.ttf`, `NotoSansHebrew-Regular.ttf`, `NotoSansThai-Regular.ttf` | Noto Naskh Arabic, Noto Sans Hebrew and Thai      | Copyright 2022 The Noto Project Authors      | `OFL.txt`                                                |
| `NotoSansDevanagari-Subset.ttf`                                                         | Noto Sans Devanagari (subset)                     | Copyright 2022 The Noto Project Authors      | `OFL.txt`                                                |
| `NotoSansSC-Subset.otf`                                                                 | Noto Sans SC (subset)                             | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `NotoSansCJKjp-Subset.otf`, `NotoSansCJKsc-Subset.otf`                                  | Noto Sans CJK JP and SC (subsets)                 | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `malformed/fuzz-name-record.otf`                                                        | Noto Sans SC (subset, mutated by the fuzzer)      | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `NotoColorEmoji-COLRv1-Subset.ttf`, `NotoColorEmoji-CBDT-Subset.ttf`                    | Noto Color Emoji 2.051 (subsets)                  | Copyright 2022 Google Inc.                   | `OFL-NotoColorEmoji.txt`                                 |
| `NotoEmoji-sbix-Subset.ttf`, `NotoEmoji-SVG-Subset.ttf`                                 | Google Color Fonts builds of Noto Emoji (subsets) | Copyright 2013 Google, Inc.                  | `Apache-2.0-color-fonts.txt`, `NOTICE-NotoEmoji-SVG.txt` |
| `OpenSans-Variable-Subset.ttf`                                                          | Open Sans, `wdth` and `wght` axes (subset)        | Copyright 2020 The Open Sans Project Authors | `OFL-OpenSans.txt`                                       |

- `malformed/` holds inputs that the `font` fuzz target derived from these fonts. They are broken on purpose and serve as regression tests.
- `web/` holds some of the fonts packed as WOFF2 and WOFF files by `scripts/generate-web-fonts.ts`, under the license of the font.

## `shaping/`

Renamed subsets for the OpenType shaping comparisons. They keep the OpenType layout features and variation axes of the source fonts and are under the SIL Open Font License 1.1.

| Fixture       | Source at Google Fonts revision `97b86ff6`                                                                             | License           |
| ------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------- |
| `Bengali.ttf` | [Noto Sans Bengali](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosansbengali) | `OFL-Bengali.txt` |
| `Hangul.ttf`  | [Noto Sans KR](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanskr)           | `OFL-Hangul.txt`  |
| `Khmer.ttf`   | [Noto Sans Khmer](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanskhmer)     | `OFL-Khmer.txt`   |
| `Lao.ttf`     | [Noto Sans Lao](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanslao)         | `OFL-Lao.txt`     |
| `Myanmar.ttf` | [Noto Sans Myanmar](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosansmyanmar) | `OFL-Myanmar.txt` |

## `fontations/`

Unchanged files from `font-test-data/test_data/ttf/` and `font-test-data/test_data/type1/` of [fontations](https://github.com/googlefonts/fontations) at revision `81cd26741b1e12d378849c1c744ec01754cc4ae3`.

For the tests of PostScript fonts and color glyphs:

| File                                                            | Font                                                                                                               | Copyright                                    | License file                                       |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | -------------------------------------------- | -------------------------------------------------- |
| `notoserif-regular.subset.pfa`, `notoserif-regular.subset.pfb`  | Noto Serif Regular 2.007 as Type 1 (subsets)                                                                       | Copyright 2015-2021 Google LLC               | `OFL.txt`                                          |
| `noto_serif_display_trimmed.ttf`, `charstring_path_ops.ttf`     | Noto Serif Display, CFF (subsets)                                                                                  | Copyright 2022 The Noto Project Authors      | `OFL.txt`                                          |
| `NotoSansJP-Regular.subset.otf`                                 | Noto Sans CJK JP (subset)                                                                                          | © 2014-2021 Adobe                            | `OFL.txt`                                          |
| `material_icons_subset.ttf`, `material_icons_subset_matrix.ttf` | Google Material Icons (one-glyph subsets)                                                                          | Copyright 2019-2023 Google LLC               | `Apache-2.0.txt`                                   |
| `cantarell_vf_trimmed.ttf`                                      | [Cantarell](https://cantarell.gnome.org/) (variable CFF2 subset)                                                   | Copyright 2019 The Cantarell Project Authors | `OFL-Cantarell.txt`                                |
| `test_glyphs-glyf_colr_1_variable.ttf`                          | Fontations' variable COLR test font, adapted from [Google Color Fonts](https://github.com/googlefonts/color-fonts) | Google and Fontations contributors           | `../Apache-2.0-color-fonts.txt`, `LICENSE-MIT.txt` |

For the comparisons of TrueType outlines, variations and metrics:

| File                                                                                                                                                                                                               | Font                                                                        | Copyright                                | License file                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------- | ---------------------------------------- | --------------------------------------- |
| `Amstelvar-avar2.A.ttf`                                                                                                                                                                                            | Amstelvar avar2 repro subset (SIL Open Font License 1.1)                    | None stated in the font                  | `OFL-Amstelvar.txt`                     |
| `avar2checker.ttf`                                                                                                                                                                                                 | avar2 checker (Apache-2.0)                                                  | None stated in the font                  | `Apache-2.0.txt`                        |
| `cubic_glyf.ttf`, `cvar.ttf`, `glyf_components.ttf`, `gvar_use_my_metrics.ttf`, `hvar_with_truncated_adv_index_map.ttf`, `interpolate_this.ttf`, `mostly_off_curve.ttf`, `simple_glyf.ttf`, `starts_off_curve.ttf` | Fontations test fonts compiled from its own TTX sources (MIT OR Apache-2.0) | Copyright (c) 2019 Fontations Developers | `LICENSE-MIT.txt`, `LICENSE-APACHE.txt` |

"Noto" is a trademark of Google LLC.
