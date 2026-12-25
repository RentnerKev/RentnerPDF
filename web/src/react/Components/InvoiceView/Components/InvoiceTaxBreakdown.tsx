/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceTaxRow,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceTable } from './InvoiceTable.tsx'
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
    const { text } = part
    const amount = part('invoiceAmount')
    return (
        <InvoiceTable part={part} headingId={headingId}>
            <thead>
                <tr>
                    <th scope="col">{text('taxCategory', 'Category')}</th>
                    <th scope="col" {...amount}>
                        {text('rate', 'Rate')}
                    </th>
                    <th scope="col" {...amount}>
                        {text('taxableAmount', 'Taxable amount')}
                    </th>
                    <th scope="col" {...amount}>
                        {text('taxAmount', 'VAT amount')}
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
        </InvoiceTable>
    )
}
