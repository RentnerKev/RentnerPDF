// The S2 invoice and the S4/S12 ledgers of the RentnerPDF adapters, written
// once against `h(component, props)`: what JSX compiles to with the
// automatic runtime (`jsx(Text, { className, children })`). The own JSX
// runtime, React and the factories each provide `h`, so S14 compares the
// three authoring paths on the same trees (see the benchmark method in benchmarks/README.md).
import type { EInvoiceOptions } from '../../../web/src/invoice/Types/presentation.types.ts'
import { ledgerLayout } from '../lib/ledger.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.types.ts'
import type { TableScenario } from '../scenarios/Types/scenario.types.ts'

/** The components the documents use. */
export type HostName =
    | 'Document'
    | 'Page'
    | 'View'
    | 'Text'
    | 'Image'
    | 'Table'
    | 'Row'
    | 'Cell'
    | 'PageNumber'
    | 'TotalPages'

/** Children as JSX passes them: one node or string, or an array of them. */
export type Children<N> = N | string | readonly (N | string)[]

type Props<N> = Record<string, unknown> & {
    readonly children?: Children<N>
}

/** Builds one node of an authoring path from a component name and its props. */
export type Build<N> = (name: HostName, props: Props<N>) => N

export interface Logo {
    readonly png: Uint8Array
    readonly widthPt: number
    readonly heightPt: number
}

// The S2 invoice, written as JSX:
//
//     <Document title={view.title}>
//         <Page size="A4" className="pt-14 px-19 pb-[64pt] text-[9pt] leading-[normal]">
//             <View className="mb-[28pt] flex justify-between">
//                 <Image src={logo} style={{ width, height }} />
//                 <View className="text-right">{supplier lines}</View>
//             </View>
//             <Text className={senderClass}>{view.senderLine}</Text>
//             <View className="mb-[24pt] flex justify-between">…</View>
//             <Text className="mb-[12pt] text-[16pt] font-bold">{view.title}</Text>
//             <Table columns={columns} cellClassName="px-[3pt]">
//                 <Row header className={headerClass}>{header cells}</Row>
//                 {view.rows.map((row) => <Row className={rowClass}>{cells}</Row>)}
//             </Table>
//             <View className="mt-[10pt] ml-auto w-[200pt]">{totals}</View>
//             <View className={footerClass}>
//                 <Text>{view.footerLine}</Text>
//                 <Text>Page <PageNumber /> of <TotalPages /></Text>
//             </View>
//         </Page>
//     </Document>
//
// Sizes and colors match the other adapters: 9 pt text with the font's own
// line height (`leading-[normal]`, as React-PDF and pdfmake), 42/57/64 pt
// margins, the item table with relative column widths, zebra rows and a rule
// below the header row, totals in a 200 pt block, the footer with the bank
// line and "Page x of y" 28 pt above the paper edge. Cells print the shared,
// pre-formatted strings. The S8 e-invoices pass `eInvoice` to `Document`,
// which embeds the invoice's Factur-X XML in a PDF/A-3b file; PDF/A needs
// a creation date, the invoice's issue date.
const muted = 'text-[7pt] text-[#6b7280]'
const headerClass = 'border-b border-[#111827] py-[4pt] font-bold'
const rowClass = 'py-[3pt] even:bg-[#f3f4f6]'
const footerClass = `absolute bottom-[28pt] left-[57pt] right-[57pt] flex justify-between ${muted}`

export function invoiceDocument<N>(
    h: Build<N>,
    view: InvoiceView,
    logo: Logo,
    eInvoice?: EInvoiceOptions,
): N {
    const columns = view.columns.map((column) => ({
        width: `${column.weight}fr`,
        align: column.align,
    }))
    function cells(values: readonly string[]): N[] {
        return view.columns.map((_, index) =>
            h('Cell', { children: values[index] ?? '' }),
        )
    }
    return h('Document', {
        title: view.title,
        ...(eInvoice === undefined
            ? {}
            : { eInvoice, creationDate: eInvoice.invoice.issueDate }),
        children: h('Page', {
            size: 'A4',
            className: 'pt-14 px-19 pb-[64pt] text-[9pt] leading-[normal]',
            children: [
                h('View', {
                    className: 'mb-[28pt] flex justify-between',
                    children: [
                        h('Image', {
                            src: logo.png,
                            style: {
                                width: logo.widthPt,
                                height: logo.heightPt,
                            },
                        }),
                        h('View', {
                            className: 'text-right',
                            children: view.supplierLines.map((line, index) =>
                                h('Text', {
                                    className: index === 0 ? 'font-bold' : '',
                                    children: line,
                                }),
                            ),
                        }),
                    ],
                }),
                h('Text', {
                    className: `mb-[6pt] ${muted}`,
                    children: view.senderLine,
                }),
                h('View', {
                    className: 'mb-[24pt] flex justify-between',
                    children: [
                        h('View', {
                            children: view.recipientLines.map((line) =>
                                h('Text', { children: line }),
                            ),
                        }),
                        h('View', {
                            children: view.meta.map(([label, value]) =>
                                h('View', {
                                    className: 'flex justify-end',
                                    children: [
                                        h('Text', {
                                            className:
                                                'w-[80pt] text-[#6b7280]',
                                            children: label,
                                        }),
                                        h('Text', { children: value }),
                                    ],
                                }),
                            ),
                        }),
                    ],
                }),
                h('Text', {
                    className: 'mb-[12pt] text-[16pt] font-bold',
                    children: view.title,
                }),
                h('Table', {
                    columns,
                    cellClassName: 'px-[3pt]',
                    children: [
                        h('Row', {
                            header: true,
                            className: headerClass,
                            children: cells(
                                view.columns.map((column) => column.header),
                            ),
                        }),
                        ...view.rows.map((values) =>
                            h('Row', {
                                className: rowClass,
                                children: cells(values),
                            }),
                        ),
                    ],
                }),
                h('View', {
                    className: 'mt-[10pt] ml-auto w-[200pt]',
                    children: view.totals.map(([label, value], index) =>
                        h('View', {
                            className:
                                index === view.totals.length - 1
                                    ? 'flex justify-between py-[2pt] font-bold'
                                    : 'flex justify-between py-[2pt]',
                            children: [
                                h('Text', { children: label }),
                                h('Text', { children: value }),
                            ],
                        }),
                    ),
                }),
                h('View', {
                    className: footerClass,
                    children: [
                        h('Text', { children: view.footerLine }),
                        h('Text', {
                            children: [
                                'Page ',
                                h('PageNumber', {}),
                                ' of ',
                                h('TotalPages', {}),
                            ],
                        }),
                    ],
                }),
            ],
        }),
    })
}

// S4 and S12, written as JSX: a data-driven table, whose rows travel to the
// engine as columns of compact data. The amounts are integer cents written
// by the column's number format; the other libraries print the same
// strings, formatted before rendering.
//
//     <Document title="Journal">
//         <Page size="A4" className="pt-[42pt] px-[57pt] pb-[78pt] text-[8pt] leading-[normal]">
//             <Table
//                 data={scenario.rows}
//                 columns={columns}
//                 cellClassName="px-[3pt]"
//                 headerClassName="h-[14pt] font-bold bg-[#e5e7eb]"
//                 rowClassName="h-[14pt] odd:bg-[#f3f4f6]"
//                 runningTotals={scenario.runningTotals ? totals : undefined}
//             />
//         </Page>
//     </Document>
const ledgerKeys = [
    'date',
    'voucher',
    'text',
    'account',
    'amountCents',
] as const

const ledgerColumns = ledgerLayout.columns.map((column, index) => {
    const key = ledgerKeys[index] ?? 'text'
    const width = column.width === null ? '1fr' : `${column.width}pt`
    return key === 'amountCents'
        ? {
              key,
              header: column.header,
              width,
              align: column.align,
              sum: true,
              format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
          }
        : { key, header: column.header, width, align: column.align }
})

export function ledgerDocument<N>(h: Build<N>, scenario: TableScenario): N {
    const { margins, fontSize, rowHeight, cellPaddingX } = ledgerLayout
    return h('Document', {
        title: 'Journal',
        children: h('Page', {
            size: 'A4',
            className: `pt-[${margins.top}pt] px-[${margins.left}pt] pb-[${margins.bottom}pt] text-[${fontSize}pt] leading-[normal]`,
            children: h('Table', {
                data: scenario.rows,
                columns: ledgerColumns,
                cellClassName: `px-[${cellPaddingX}pt]`,
                headerClassName: `h-[${rowHeight}pt] font-bold bg-[${ledgerLayout.headerFill}]`,
                rowClassName: `h-[${rowHeight}pt] odd:bg-[${ledgerLayout.zebraFill}]`,
                ...(scenario.runningTotals
                    ? {
                          runningTotals: {
                              carryForwardLabel: ledgerLayout.carryForwardLabel,
                              broughtForwardLabel:
                                  ledgerLayout.broughtForwardLabel,
                              className: `h-[${rowHeight}pt] font-bold`,
                          },
                      }
                    : {}),
            }),
        }),
    })
}
