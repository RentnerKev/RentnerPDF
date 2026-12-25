/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceLineRow as Line,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceLineRow } from './InvoiceLineRow.tsx'
import { InvoiceTable } from './InvoiceTable.tsx'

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
    const { text } = part
    const amount = part('invoiceAmount')
    return (
        <InvoiceTable part={part} headingId={headingId}>
            <thead>
                <tr>
                    <th scope="col">{text('position', 'No.')}</th>
                    <th scope="col">{text('item', 'Item')}</th>
                    <th scope="col" {...amount}>
                        {text('quantity', 'Quantity')}
                    </th>
                    <th scope="col" {...amount}>
                        {text('unitPrice', 'Unit price')}
                    </th>
                    <th scope="col">{text('tax', 'VAT')}</th>
                    <th scope="col" {...amount}>
                        {text('netAmount', 'Net amount')}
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
        </InvoiceTable>
    )
}
