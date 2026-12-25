/** @jsxImportSource react */
import type { ReactElement } from 'react'
import { onDemand } from '../../../on-demand.ts'
import type {
    InvoiceField,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceValue } from './InvoiceValue.tsx'

// Few invoices embed files; what saves them comes with the first one.
const InvoiceAttachment = onDemand(
    async () => (await import('./InvoiceAttachment.tsx')).InvoiceAttachment,
)

/**
 * Labelled values; the values of one field are lines of it, and a file that
 * it embeds comes last. The fields of an invoice keep their order, and notes
 * may share a label.
 */
export function InvoiceFieldList({
    part,
    original,
    fields,
    onError,
}: InvoiceValueProps & {
    readonly fields: readonly InvoiceField[]
    /** Called when an embedded file cannot be saved. */
    readonly onError?: (error: unknown) => void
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
                    {field.attachment && (
                        <dd>
                            <InvoiceAttachment
                                part={part}
                                attachment={field.attachment}
                                onError={onError}
                            />
                        </dd>
                    )}
                </div>
            ))}
        </dl>
    )
}
