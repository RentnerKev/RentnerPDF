# Roadmap

This is the direction for 2027, as of 2026-12-23. It states intentions, not promises, and has no fixed dates. [Milestones](https://github.com/RentnerKev/RentnerPDF/milestones) hold the current scope of each release.

## Next release

- **v1.4.0:** render Tailwind's opacity, gradients, transforms, shadows, columns, space and lines between children, styled underlines, grid item alignment and invisible boxes in documents, the viewer and the live preview, and promote `renderToStream()`, render progress, `getInvoiceFile()` and the Vite plugin to stable APIs.

## Later in 2027

| Area                   | Goal                                                                                                         |
| ---------------------- | ------------------------------------------------------------------------------------------------------------ |
| Accessibility          | PDF/UA-2, structure inside paragraphs (links and emphasis) and tagged tables of contents                     |
| Editing existing PDFs  | More form controls and annotation types, and encrypted output                                                |
| Stability and security | Branch coverage of at least 80 %, a software bill of materials for each release and longer fuzzing campaigns |

Two earlier goals are reached. CI measures the [test coverage](../.github/CONTRIBUTING.md#test-coverage), which is above 90 % for Rust and TypeScript since December 2026, and checks that [release builds are repeatable](../.github/AUTOMATION.md#repeat-a-release-build).

[Not supported yet](usage.md#not-supported-yet) lists the current gaps in detail.

## Not planned

- **Rendering web pages.** RentnerPDF lays out documents for print. It does not aim to replace a browser for arbitrary HTML and CSS.
- **Network or file access in the engine.** Applications load their assets and pass the bytes. This keeps untrusted documents away from the server's network and disk.
- **Third-party runtime dependencies in the engine.** New features are written in-tree. CI rejects external crates in the shipped builds.

To propose a change of direction, open an [issue](https://github.com/RentnerKev/RentnerPDF/issues).
