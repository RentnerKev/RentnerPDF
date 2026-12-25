/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import type {
    InvoiceLineRow as Line,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceFieldList } from './InvoiceFieldList.tsx'
import { InvoiceValue } from './InvoiceValue.tsx'

/** Cells of the line items; the details below span all of them. */
const lineColumns = 6

/** A line item and, when opened, its details in a row below it. */
export const InvoiceLineRow = memo(function InvoiceLineRow({
    part,
    original,
    line,
    index,
    detailsId,
    expanded,
    onToggle,
}: InvoiceValueProps & {
    readonly line: Line
    readonly index: number
    readonly detailsId: string
    readonly expanded: boolean
    readonly onToggle: (index: number) => void
}): ReactElement {
    const amount = part('invoiceAmount')
    return (
        <>
            <tr>
                <td>
                    <InvoiceValue text={line.id} original={original} />
                </td>
                <td>
                    {line.details.length > 0 ? (
                        <button
                            type="button"
                            {...part('invoiceLineButton')}
                            aria-expanded={expanded}
                            aria-controls={expanded ? detailsId : undefined}
                            onClick={() => onToggle(index)}
                        >
                            <span aria-hidden="true">
                                {expanded ? '▾ ' : '▸ '}
                            </span>
                            {line.name ? (
                                <InvoiceValue
                                    text={line.name}
                                    original={original}
                                />
                            ) : (
                                part.text('details', 'Details')
                            )}
                        </button>
                    ) : (
                        <InvoiceValue text={line.name} original={original} />
                    )}
                </td>
                <td {...amount}>
                    <InvoiceValue text={line.quantity} original={original} />
                </td>
                <td {...amount}>
                    <InvoiceValue text={line.price} original={original} />
                </td>
                <td>
                    <InvoiceValue text={line.vat} original={original} />
                </td>
                <td {...amount}>
                    <InvoiceValue text={line.netAmount} original={original} />
                </td>
            </tr>
            {expanded && (
                <tr id={detailsId}>
                    <td colSpan={lineColumns} {...part('invoiceLineDetails')}>
                        <InvoiceFieldList
                            part={part}
                            original={original}
                            fields={line.details}
                        />
                    </td>
                </tr>
            )}
        </>
    )
})
