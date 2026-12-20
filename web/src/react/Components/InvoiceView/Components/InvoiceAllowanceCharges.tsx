/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceAllowanceChargeRow,
    InvoiceValueProps,
} from '../Types/invoice-view.ts'
import { InvoiceValue } from './InvoiceValue.tsx'

/** Allowances and charges of the whole document. */
export function InvoiceAllowanceCharges({
    part,
    original,
    rows,
    headingId,
}: InvoiceValueProps & {
    readonly rows: readonly InvoiceAllowanceChargeRow[]
    readonly headingId: string
}): ReactElement {
    const amount = part('invoiceAmount')
    return (
        <table {...part('invoiceTable')} aria-labelledby={headingId}>
            <thead>
                <tr>
                    <th scope="col">Type</th>
                    <th scope="col">Reason</th>
                    <th scope="col">Basis</th>
                    <th scope="col">VAT</th>
                    <th scope="col" {...amount}>
                        Amount
                    </th>
                </tr>
            </thead>
            <tbody>
                {rows.map((row, index) => (
                    // Rows keep the order of the XML.
                    <tr key={index}>
                        <td>{row.kind}</td>
                        <td>
                            <InvoiceValue
                                text={row.reason}
                                original={original}
                            />
                        </td>
                        <td>
                            <InvoiceValue
                                text={row.basis}
                                original={original}
                            />
                        </td>
                        <td>
                            <InvoiceValue text={row.vat} original={original} />
                        </td>
                        <td {...amount}>
                            <InvoiceValue
                                text={row.amount}
                                original={original}
                            />
                        </td>
                    </tr>
                ))}
            </tbody>
        </table>
    )
}
