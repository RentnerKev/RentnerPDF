/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceLineRow as Line,
    InvoiceValueProps,
} from '../Types/invoice-view.ts'
import { InvoiceLineRow } from './InvoiceLineRow.tsx'

/** The line items, with their details on demand. */
export function InvoiceLines({
    part,
    original,
    lines,
    headingId,
    expandedLines,
    onToggle,
}: InvoiceValueProps & {
    readonly lines: readonly Line[]
    readonly headingId: string
    readonly expandedLines: ReadonlySet<number>
    readonly onToggle: (index: number) => void
}): ReactElement {
    const amount = part('invoiceAmount')
    return (
        <table {...part('invoiceTable')} aria-labelledby={headingId}>
            <thead>
                <tr>
                    <th scope="col">No.</th>
                    <th scope="col">Item</th>
                    <th scope="col" {...amount}>
                        Quantity
                    </th>
                    <th scope="col" {...amount}>
                        Unit price
                    </th>
                    <th scope="col">VAT</th>
                    <th scope="col" {...amount}>
                        Net amount
                    </th>
                </tr>
            </thead>
            <tbody>
                {lines.map((line, index) => (
                    <InvoiceLineRow
                        // Lines keep their order and may share an ID.
                        key={index}
                        part={part}
                        original={original}
                        line={line}
                        index={index}
                        detailsId={`${headingId}-${index}`}
                        expanded={expandedLines.has(index)}
                        onToggle={onToggle}
                    />
                ))}
            </tbody>
        </table>
    )
}
