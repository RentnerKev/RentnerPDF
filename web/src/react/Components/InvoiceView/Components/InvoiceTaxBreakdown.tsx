/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceTaxRow,
    InvoiceValueProps,
} from '../Types/invoice-view.ts'
import { InvoiceValue } from './InvoiceValue.tsx'

/** The VAT breakdown by category and rate. */
export function InvoiceTaxBreakdown({
    part,
    original,
    rows,
    headingId,
}: InvoiceValueProps & {
    readonly rows: readonly InvoiceTaxRow[]
    readonly headingId: string
}): ReactElement {
    const amount = part('invoiceAmount')
    return (
        <table {...part('invoiceTable')} aria-labelledby={headingId}>
            <thead>
                <tr>
                    <th scope="col">Category</th>
                    <th scope="col" {...amount}>
                        Rate
                    </th>
                    <th scope="col" {...amount}>
                        Taxable amount
                    </th>
                    <th scope="col" {...amount}>
                        VAT amount
                    </th>
                </tr>
            </thead>
            <tbody>
                {rows.map((row, index) => (
                    // Rows keep the order of the XML.
                    <tr key={index}>
                        <td>
                            <InvoiceValue
                                text={row.category}
                                original={original}
                            />
                            {row.exemption && (
                                <div>
                                    <InvoiceValue
                                        text={row.exemption}
                                        original={original}
                                    />
                                </div>
                            )}
                        </td>
                        <td {...amount}>
                            <InvoiceValue text={row.rate} original={original} />
                        </td>
                        <td {...amount}>
                            <InvoiceValue
                                text={row.taxableAmount}
                                original={original}
                            />
                        </td>
                        <td {...amount}>
                            <InvoiceValue
                                text={row.taxAmount}
                                original={original}
                            />
                        </td>
                    </tr>
                ))}
            </tbody>
        </table>
    )
}
