import { NodeCompiler } from '@myriaddreamin/typst-ts-node-compiler'
import { resolve } from 'node:path'
import {
    ledgerCells,
    ledgerLayout,
    ledgerStatementPages,
} from '../lib/ledger.ts'
import { reportPageLabel } from '../lib/text-report.ts'
import { harnessRoot } from '../orchestrate/paths.ts'
import { chartLayout, chartSvg } from '../scenarios/charts.ts'
import type {
    ChartsScenario,
    ImagesScenario,
} from '../scenarios/Types/scenario.types.ts'
import type { Adapter } from './Types/adapter.types.ts'

// Fixture values reach Typst as data, and binary inputs are shadowed in
// memory under the workspace so the compiler never needs asset I/O.
const preamble = `
#let data = json(bytes(sys.inputs.fixture))
#set document(title: data.title)
#set text(font: "Roboto", size: 9pt, fallback: false)
`

const hello = `
#set page(paper: "a4", margin: (x: 57pt, top: 42pt, bottom: 64pt))
#text(size: 12pt, data.text)
`

const invoice = `
#let view = data.view
#let muted = rgb("#6b7280")
#set page(
  paper: "a4",
  margin: (x: 57pt, top: 42pt, bottom: 64pt),
  footer: text(size: 7pt, fill: muted, grid(
    columns: (1fr, auto), view.footerLine, data.pageLabel,
  )),
)
#grid(
  columns: (1fr, 1fr),
  image("invoice-logo.png", width: 120pt, height: 36pt),
  align(right, stack(spacing: 2pt, ..view.supplierLines.enumerate().map(
    ((index, line)) => text(weight: if index == 0 { "medium" } else { "regular" }, line),
  ))),
)
#v(26pt)
#text(size: 7pt, fill: muted, view.senderLine)
#v(6pt)
#grid(
  columns: (1fr, 200pt),
  stack(spacing: 2pt, ..view.recipientLines.map(text)),
  grid(columns: (90pt, auto), row-gutter: 3pt,
    ..view.meta.map(((label, value)) => (text(fill: muted, label), text(value))).flatten(),
  ),
)
#v(20pt)
#text(size: 16pt, weight: "medium", view.title)
#v(10pt)
#table(
  columns: view.columns.map(column => column.weight * 1fr),
  align: (x, y) => if view.columns.at(x).align == "right" { right } else { left },
  inset: (x: 4pt, y: 3pt),
  fill: (x, y) => if y > 0 and calc.even(y) { rgb("#f3f4f6") },
  stroke: none,
  table.header(..view.columns.map(column => text(weight: "medium", column.header))),
  table.hline(),
  ..view.rows.flatten().map(text),
)
#v(10pt)
#align(right, table(
  columns: (110pt, 85pt),
  align: (left, right),
  inset: 3pt,
  stroke: none,
  ..view.totals.enumerate().map(((index, values)) =>
    values.map(value => text(weight: if index == view.totals.len() - 1 { "medium" } else { "regular" }, value)),
  ).flatten(),
))
`

const typography = `
#set page(paper: "a4", margin: 40pt)
#set text(size: 12pt)
#text(size: 18pt, weight: "medium", data.title)
#v(12pt)
#block(width: 110pt)[
  #set par(justify: true)
  #text(lang: "de", hyphenate: true, data.latin)
]
#v(12pt)
#text(font: "Noto Naskh Arabic", lang: "ar", dir: rtl, data.arabic)

#text(font: "Noto Sans SC", lang: "zh", region: "CN", data.chinese)

#text(font: "Noto Color Emoji", data.emoji)
`

const gallery = `
#set page(paper: "a4", margin: data.margin * 1pt)
#for (page, rows) in data.pages.enumerate() {
  if page > 0 { pagebreak() }
  for row in rows {
    grid(
      columns: (data.width * 1pt,) * row.len(),
      column-gutter: data.columnGap * 1pt,
      ..row.map(entry => stack(
        spacing: 2pt,
        image(entry.path, width: 100%, height: data.height * 1pt),
        text(entry.caption),
      )),
    )
    v(data.rowGap * 1pt)
  }
}
`

const pageNumber = `context align(right, text(size: 7pt, fill: rgb("#6b7280"),
  "Page " + str(counter(page).get().first()) + " of " + str(counter(page).final().first()),
))`

const report = `
#set page(paper: "a4", margin: (x: 57pt, top: 42pt, bottom: 64pt), footer: ${pageNumber})
#set text(size: 10pt, top-edge: 0.8em, bottom-edge: -0.2em)
#set par(leading: 4pt, spacing: 6pt)
#for (index, chapter) in data.chapters.enumerate() {
  if index > 0 { pagebreak() }
  text(size: 18pt, weight: "medium", chapter.title)
  parbreak()
  text(chapter.intro)
  parbreak()
  for section in chapter.sections {
    v(10pt)
    text(size: 12pt, weight: "medium", section.heading)
    parbreak()
    for paragraph in section.paragraphs {
      text(paragraph)
      parbreak()
    }
  }
}
`

const ledger = `
#let layout = data.layout
#let margins = layout.margins
#set page(paper: "a4", margin: (
  left: margins.left * 1pt, right: margins.right * 1pt,
  top: margins.top * 1pt, bottom: margins.bottom * 1pt,
), footer: ${pageNumber})
#set text(size: layout.fontSize * 1pt)
#let carry-row(label, total) = if total == none { () } else {
  (
    table.cell(colspan: layout.columns.len() - 1, fill: none, text(weight: "bold", label)),
    table.cell(fill: none, text(weight: "bold", total)),
  )
}
// Like the other adapters, stripe the 1st, 3rd, ... booking of the whole
// ledger: offset is the ledger index of the first booking in rows, and the
// header and any brought-forward row sit above that booking.
#let ledger-table(rows, brought: none, carried: none, offset: 0) = table(
  columns: layout.columns.map(column => if column.width == none { 1fr } else { column.width * 1pt }),
  rows: layout.rowHeight * 1pt,
  inset: (x: layout.cellPaddingX * 1pt, y: 0pt),
  align: (x, y) => (if layout.columns.at(x).align == "right" { right } else { left }) + horizon,
  stroke: none,
  fill: (x, y) => if y == 0 { rgb(layout.headerFill) } else if calc.even(offset + y - (if brought == none { 1 } else { 2 })) { rgb(layout.zebraFill) },
  table.header(..layout.columns.map(column => text(weight: "medium", column.header))),
  ..carry-row(layout.broughtForwardLabel, brought),
  ..rows.flatten().map(text),
  ..carry-row(layout.carryForwardLabel, carried),
)
`

const table = `${ledger}
#ledger-table(data.rows)
`

const statement = `${ledger}
#let offset = 0
#for (index, page) in data.pages.enumerate() {
  if index > 0 { pagebreak() }
  ledger-table(page.rows, brought: page.broughtForward, carried: page.carryForward, offset: offset)
  offset += page.rows.len()
}
`

type Gallery = ImagesScenario | ChartsScenario

/** Prepare stable per-document assets on the first render in each process. */
const galleryFixture = (compiler: NodeCompiler, scenario: Gallery) => {
    if (scenario.kind === 'images') {
        const { photos, icons } = scenario.images()
        const { widthPt, heightPt, columnGapPt, rowGapPt } = scenario.cell
        return {
            margin: 40,
            width: widthPt,
            height: heightPt,
            columnGap: columnGapPt,
            rowGap: rowGapPt,
            pages: scenario.pageRows.map((rows) =>
                rows.map((row) =>
                    row.map((cell) => {
                        const photo = cell.kind === 'photo'
                        const bytes = (photo ? photos : icons)[cell.index]
                        if (bytes === undefined)
                            throw new Error(
                                `Missing ${cell.kind} ${cell.index}`,
                            )
                        const path = `${cell.kind}-${cell.index}.${photo ? 'jpg' : 'png'}`
                        compiler.mapShadow(
                            resolve(harnessRoot, path),
                            Buffer.from(bytes),
                        )
                        return { path, caption: cell.caption }
                    }),
                ),
            ),
        }
    }
    const { width, height, margin, gap } = chartLayout
    return {
        margin,
        width,
        height,
        columnGap: gap,
        rowGap: gap,
        pages: scenario.pageRows.map((rows, page) =>
            rows.map((row, across) =>
                row.map((chart, column) => {
                    const path = `chart-${page}-${across}-${column}.svg`
                    compiler.mapShadow(
                        resolve(harnessRoot, path),
                        Buffer.from(chartSvg(chart)),
                    )
                    return { path, caption: chart.caption }
                }),
            ),
        ),
    }
}

export const typstAdapter: Adapter = {
    setup: async ({ fonts, logo, typographyFonts }) => {
        const compiler = NodeCompiler.create({
            workspace: harnessRoot,
            fontArgs: [
                {
                    fontBlobs: [
                        fonts.regular.bytes,
                        fonts.bold.bytes,
                        ...(typographyFonts ?? []),
                    ].map((font) => Buffer.from(font)),
                },
            ],
        })
        compiler.mapShadow(
            resolve(harnessRoot, 'invoice-logo.png'),
            Buffer.from(logo.png),
        )
        let lastGallery: { scenario: Gallery; fixture: string } | undefined
        const render = (source: string, fixture: string): Uint8Array => {
            // Age the compiler's cache between documents so a long batch of
            // distinct invoices cannot accumulate every previous layout.
            compiler.evictCache(10)
            return compiler.pdf(
                { mainFileContent: preamble + source, inputs: { fixture } },
                { pdfTags: false },
            )
        }
        return {
            render: async (scenario) => {
                switch (scenario.kind) {
                    case 'hello':
                        return render(
                            hello,
                            JSON.stringify({
                                title: scenario.title,
                                text: scenario.text,
                            }),
                        )
                    case 'invoice':
                        return render(
                            invoice,
                            JSON.stringify({
                                title: scenario.title,
                                view: scenario.view,
                                pageLabel: reportPageLabel(1, 1),
                            }),
                        )
                    case 'report':
                        return render(report, JSON.stringify(scenario.report))
                    case 'table': {
                        const { rows, runningTotals, title } = scenario
                        const fixture = runningTotals
                            ? { pages: ledgerStatementPages(rows) }
                            : { rows: rows.map(ledgerCells) }
                        return render(
                            runningTotals ? statement : table,
                            JSON.stringify({
                                title,
                                layout: ledgerLayout,
                                ...fixture,
                            }),
                        )
                    }
                    case 'images':
                    case 'charts': {
                        if (lastGallery?.scenario !== scenario) {
                            lastGallery = {
                                scenario,
                                fixture: JSON.stringify({
                                    title: scenario.title,
                                    ...galleryFixture(compiler, scenario),
                                }),
                            }
                        }
                        return render(gallery, lastGallery.fixture)
                    }
                    case 'typography': {
                        const { title, latin, arabic, chinese, emoji } =
                            scenario
                        return render(
                            typography,
                            JSON.stringify({
                                title,
                                latin,
                                arabic,
                                chinese,
                                emoji,
                            }),
                        )
                    }
                }
            },
        }
    },
}
