# Spike A – Pagination model

Decision: **D-03 – Layout and pagination model** ([04 – Architecture](../04-architecture.md#d-03--layout-and-pagination-model)). Date: 30.11.2026. Status: **Accepted** at the decision gate.

> [!NOTE]
> The spike code was deleted at the Phase 0 decision gate. Code links point to commit [`0ce7af5`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52), where the reproduce steps below still work.

## Question

Does the proposed model hold up in code: our own fragmentation-aware engine with a region protocol and continuation state, and Taffy's flexbox algorithm running on our own tree? Can it express the business-document rules (repeated table headers, running totals, keep rules, widows/orphans, page x of y) and guarantee termination?

## Setup

| Item         | Value                                                                                                                                                                                                     |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Code         | [`core/spikes/pagination`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/pagination) (standalone Cargo workspace, not part of the product workspace) |
| Taffy        | 0.16.0, low-level API (`LayoutPartialTree`, `CacheTree`, `LayoutFlexboxContainer`, `compute_flexbox_layout`, `compute_leaf_layout`), no `TaffyTree`                                                       |
| Text         | Stand-in: greedy word wrap with an average advance of 0.5 em. The real text stack comes from Spike B; pagination only needs line lists and heights                                                        |
| Debug output | krilla (`main` at `e750d27`) draws fragment outlines and text to a PDF                                                                                                                                    |
| Tests        | 9 scenario tests and a `proptest` property test (300 cases per run; 5,000 cases checked once)                                                                                                             |
| Machine      | Windows 11 Pro, Intel Core i7-1255U, 24 GB RAM; Rust 1.99.1 release build                                                                                                                                 |

Reproduce (from `core/spikes/pagination`):

```bash
cargo test
PROPTEST_CASES=5000 cargo test --release --test properties
cargo run --release --bin pagination-spike-cli -- demo ../../target/spikes/pagination/out/account-statement.pdf
cargo run --release --bin pagination-spike-cli -- bench
```

## Model

Every formatting context implements one call: place as much as fits into the remaining space and return
`Done`, `Split(continuation)` or `Wrap` (nothing fits). The continuation state is a small enum (`Lines { next }`, `Flow { index, child }`, `Table { next_row, carried }`); the paginator calls the root flow once per page with the previous continuation. This is the QuestPDF "space plan" / Typst "regions" idea in about 700 lines.

| Context              | Breaks                             | Rules implemented                                                                                                                                                 |
| -------------------- | ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Flow (body, `Block`) | Between children, recursively      | Page breaks (ignored at the top of a page), gaps                                                                                                                  |
| Paragraph            | Between lines                      | Orphans and widows (2/2), continuation by line index                                                                                                              |
| Heading              | Never split                        | Keep with next: rolled back if the next item cannot start on the page                                                                                             |
| `Keep` group         | Atomic if it fits on an empty page | Measured by a dry run; groups taller than a page flow normally (diagnosed)                                                                                        |
| Image                | Atomic                             | Moves to the next page; taller than a page: forced and clipped once                                                                                               |
| Flex row             | Atomic line laid out by Taffy      | Widths from `flex-grow`/`flex-basis`, heights from our text measurement                                                                                           |
| Table                | Between rows                       | Repeated header on every page, running totals ("brought forward" / "carried forward"), space reserved for the carried-forward row, rows taller than a page forced |
| Page template        | –                                  | Header, footer with "Page x of y" after the body is paginated                                                                                                     |

Guaranteed progress: on an empty page every context must place something (forcing oversized content if needed). The paginator treats a page without progress as an error, and a trailing page break does not create an empty last page.

Wrap diagnostics record why content moved or was forced (`KeepWithNext`, `KeepTogether`, `KeepTogetherTooTall`, `WidowsOrphans`, `DoesNotFit`, `ForcedOversize`), per page and item. They are the basis for the planned "why did this block move?" developer feature.

## Results

### Correctness

The property test generates random documents with nested blocks and keep groups (depth 2), paragraphs (0–400 words), headings, images (up to 1,400 pt, taller than a page), page breaks, flex rows and tables (0–120 rows, random cell lengths, with and without running totals). For every document it checks:

- Pagination terminates and every page has content.
- Every paragraph's lines appear exactly once, in order, with continuous line indices.
- Every image and every table row appears exactly once, rows in order, and each table page starts with its header.
- No non-forced fragment leaves the content box.
- Items appear in document order.
- Carried-forward amounts equal the sum of all rows placed so far; brought-forward equals the previous carried-forward.
- Split paragraphs with at least four lines respect orphans and widows.
- The footer reads "Page x of y".

300 cases run in every `cargo test`; 5,000 cases passed in a release run. The property test found two real bugs during the spike, both fixed:

1. A trailing page break produced an empty last page.
2. Rolling back after a "does not fit" decision also discarded the diagnostic that explained the move. Probe rollbacks (keep with next) and move rollbacks are now separate operations.

The account statement sample (14 pages) was inspected visually: repeated table header, "Carried forward" at the bottom and "Brought forward" at the top of the next page, keep-with-next for a heading, a forced oversized image, and a Taffy-distributed flex row (address, text, image).

### Performance (release, pagination only)

| Document                            | Pages | Fragments | Time    | Per page |
| ----------------------------------- | ----- | --------- | ------- | -------- |
| Account statement sample            | 14    | 336       | 1.0 ms  | 68 µs    |
| Table, 10,000 rows, running totals  | 312   | 11,558    | 15.9 ms | 51 µs    |
| Table, 100,000 rows, running totals | 3,115 | 115,573   | 165 ms  | 53 µs    |
| Text report                         | 800   | 5,600     | 73 ms   | 91 µs    |
| Text report                         | 4,000 | 28,000    | 375 ms  | 94 µs    |

Peak memory of the whole benchmark process was 61 MiB, with all fragments of all documents kept in memory. In the product, finished pages go to the writer page by page (D-11), so layout memory stays bounded. Paragraph text is re-wrapped on every page a paragraph spans; caching the line lists is an easy optimization once the real text stack exists.

### Taffy integration

- Implementing the low-level traits on our own arena works with about 150 lines, including our own text measurement for leaves.
- Taffy 0.16 also requires `LayoutContainingBlock` for the root layout (out-of-flow children), even when no absolute children exist.
- Minimum sizes must stay `auto` (CSS `min-width: auto`). A `min-size` of 0 lets flex items shrink below their longest word, which splits words.
- Taffy sizes a flex line well; fragmenting inside a flex line is not something Taffy offers. Rows stay atomic in this spike, as planned for v1.

## Findings

1. The region protocol with continuation state is simple, testable and fast. Business rules map onto it naturally: running totals are only another field in the table continuation.
2. Property testing is essential for this part of the engine. It found two bugs that hand-written scenarios missed.
3. Taffy is a good fit for flexbox (and grid) sizing inside our tree, not for fragmentation; the split of responsibilities in D-03 is confirmed.

## Open points for the product implementation

- Fragmenting flex rows and grid rows in parallel (a sidebar and a main column continuing together) is not covered; v1 keeps lines atomic and forces oversized ones, as decided.
- Multi-line table cells are laid out correctly but the debug renderer prints cells on one line; real cell content becomes nested flows.
- Header/footer heights are fixed here. Content-dependent headers (running markers) need the bounded re-run described in D-03.
- Column widths are `fr`-only; auto widths from content (min/max-content per column) belong to the real table implementation.

## Recommendation

- **Confirm D-03** as written: our own fragmentation-aware engine with the region protocol and continuation state; Taffy's flexbox/grid algorithms on our own tree for sizing; atomic flex/grid lines in v1.
- Make the property test suite (generators plus invariants) a first-class part of the product's layout crate from Phase 1, including the diagnostics invariants.
- Expose the wrap diagnostics through `renderDetailed()` as planned (Phase 2).
