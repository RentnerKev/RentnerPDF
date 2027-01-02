# Roadmap

This is the direction for 2027, as of 2027-01-01. It states intentions, not promises, and has no fixed dates. [Milestones](https://github.com/RentnerKev/RentnerPDF/milestones) hold the current scope of each release.

## Later in 2027

| Area                   | Goal                                                                                                                                                                                                   |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Accessibility          | PDF/UA-2                                                                                                                                                                                               |
| Stable APIs            | Promote the render worker, the previews and downloads in the browser and the writing of e-invoices in v1.6.0 if no incompatible change follows after v1.5.0 ([conditions](usage.md#experimental-apis)) |
| Editing existing PDFs  | More annotation types                                                                                                                                                                                  |
| Stability and security | Branch coverage of at least 80 %, a software bill of materials for each release and longer fuzzing campaigns                                                                                           |

Two earlier goals are reached. CI measures the [test coverage](../.github/CONTRIBUTING.md#test-coverage), which is above 90 % for Rust and TypeScript since December 2026, and checks that [release builds are repeatable](../.github/AUTOMATION.md#repeat-a-release-build).

[Not supported yet](usage.md#not-supported-yet) lists the current gaps in detail.

## Not planned

- **Rendering web pages.** RentnerPDF lays out documents for print. It does not aim to replace a browser for arbitrary HTML and CSS.
- **Network or file access for documents.** Applications pass the bytes of their assets or name files of their project with `file()` and `fonts`. A document from a user cannot name any. This keeps it away from the server's network and disk.
- **Third-party runtime dependencies in the engine.** New features are written in-tree. CI rejects external crates in the shipped builds.

To propose a change of direction, open an [issue](https://github.com/RentnerKev/RentnerPDF/issues).
