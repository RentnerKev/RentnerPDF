# Shared test fixtures

Inputs used by both the Rust tests in `core/` and the TypeScript tests in `web/src/tests`.

| Path                            | Content                                                                                                                           |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `ir/`                           | IR documents (JSON) that both sides must accept: the contract between TypeScript and Rust                                         |
| `fonts/NotoSans-Regular.ttf`    | Noto Sans Regular, SIL Open Font License 1.1 (`fonts/NotoSans-OFL.txt`); test font only                                           |
| `classname/tailwind-merge.json` | `tailwind-merge` 3.7.1 output for representative class lists (Spike F); computed styles must not change with or without `twMerge` |
