# Shared test fixtures

Inputs used by the Rust tests in `core/`, the TypeScript tests in `web/src/tests` and the text oracle in `core/oracles/text`.

| Path                                | Content                                                                                                                           |
| ----------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `ir/`                               | IR documents (JSON) that both sides must accept: the contract between TypeScript and Rust                                         |
| `documents/`                        | IR of the output corpus written in JSX in `web/src/tests/corpus` (`bun run fixtures:generate`): snapshot, visual, determinism     |
| `classname/tailwind-merge.json`     | `tailwind-merge` 3.7.1 output for representative class lists (Spike F); computed styles must not change with or without `twMerge` |
| `text/corpus.json`                  | Text corpus (Latin, German, Arabic, Hebrew, bidi, forced breaks) for the text tests and the Parley oracle                         |
| `fonts/NotoSansHebrew-Regular.ttf`  | Noto Sans Hebrew Regular, SIL Open Font License 1.1 (`fonts/OFL.txt`); test font only                                             |
| `fonts/NotoNaskhArabic-Regular.ttf` | Noto Naskh Arabic Regular, SIL Open Font License 1.1 (`fonts/OFL.txt`); test font only                                            |
| `fonts/sources.json`                | Pinned download URLs and SHA-256 hashes of the test fonts, verified by `web/src/tests/engine/default-fonts.test.ts`               |

Tests use Noto Sans from `web/src/fonts`, the default font family the npm package ships, instead of a second copy here.
