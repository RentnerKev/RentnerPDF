/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceAllowanceChargeRow,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceTable } from './InvoiceTable.tsx'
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
    const { text } = part
    const amount = part('invoiceAmount')
    return (
        <InvoiceTable part={part} headingId={headingId}>
            <thead>
                <tr>
                    <th scope="col">{text('chargeKind', 'Type')}</th>
                    <th scope="col">{text('reason', 'Reason')}</th>
                    <th scope="col">{text('basis', 'Basis')}</th>
                    <th scope="col">{text('tax', 'VAT')}</th>
                    <th scope="col" {...amount}>
                        {text('amount', 'Amount')}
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
        </InvoiceTable>
    )
}
