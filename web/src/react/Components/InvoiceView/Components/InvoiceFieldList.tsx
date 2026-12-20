/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceField,
    InvoiceValueProps,
} from '../Types/invoice-view.ts'
import { InvoiceValue } from './InvoiceValue.tsx'

/**
 * Labelled values; the values of one field are lines of it. The fields of an
 * invoice keep their order, and notes may share a label.
 */
export function InvoiceFieldList({
    part,
    original,
    fields,
}: InvoiceValueProps & {
    readonly fields: readonly InvoiceField[]
}): ReactElement {
    return (
        <dl {...part('invoiceFields')}>
            {fields.map((field, index) => (
                <div key={index}>
                    <dt>{field.label}</dt>
                    {field.values.map((value, line) => (
                        <dd key={line}>
                            <InvoiceValue text={value} original={original} />
                        </dd>
                    ))}
                </div>
            ))}
        </dl>
    )
}
