/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type { InvoiceField, InvoiceValueProps } from '../Types/invoice-view.ts'
import { InvoiceValue } from './InvoiceValue.tsx'

/** The document totals, each amount beside its name. */
export function InvoiceTotals({
    part,
    original,
    totals,
    headingId,
}: InvoiceValueProps & {
    readonly totals: readonly InvoiceField[]
    readonly headingId: string
}): ReactElement {
    const amount = part('invoiceAmount')
    return (
        <table
            {...part('invoiceTable', 'invoiceTotals')}
            aria-labelledby={headingId}
        >
            <tbody>
                {totals.map(({ label, values }, index) => (
                    <tr key={index}>
                        <th scope="row">{label}</th>
                        <td {...amount}>
                            <InvoiceValue
                                text={values[0]}
                                original={original}
                            />
                        </td>
                    </tr>
                ))}
            </tbody>
        </table>
    )
}
