/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { useInvoiceAttachmentLogic } from '../Hooks/useInvoiceAttachmentLogic.ts'
import type { InvoiceAttachmentProps } from '../Types/invoice-attachment.types.ts'

/**
 * Saves a file that the invoice embeds, under the name on its button. The
 * name reads from left to right, so that its extension stays at the end.
 */
export const InvoiceAttachment = memo(function InvoiceAttachment(
    props: InvoiceAttachmentProps,
): ReactElement {
    const { part } = props
    const { text } = part
    const { state, handler } = useInvoiceAttachmentLogic(props)
    // The name has an element of its own, wherever the text has it.
    const [before, after] = text(
        'downloadInvoiceAttachmentButton',
        'Download \0',
        '\0',
    ).split('\0')
    return (
        <>
            <button
                type="button"
                {...part('button', 'downloadInvoiceAttachmentButton')}
                onClick={handler.handleDownload}
            >
                <span>
                    {before}
                    <bdi dir="ltr">{state.name}</bdi>
                    {after}
                </span>
            </button>
            {state.isDamaged && (
                <p role="alert" {...part('invoiceNote', 'error')}>
                    {text(
                        'attachmentDamaged',
                        'Could not save this file: its content is damaged.',
                    )}
                </p>
            )}
        </>
    )
})
