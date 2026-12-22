/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { useInvoiceAttachmentLogic } from '../Hooks/useInvoiceAttachmentLogic.ts'
import type { InvoiceAttachmentProps } from '../Types/invoice-attachment.ts'

/**
 * Saves a file that the invoice embeds, under the name on its button. The
 * name reads from left to right, so that its extension stays at the end.
 */
export const InvoiceAttachment = memo(function InvoiceAttachment({
    part,
    ...props
}: InvoiceAttachmentProps): ReactElement {
    const { state, handler } = useInvoiceAttachmentLogic(props)
    return (
        <>
            <button
                type="button"
                {...part('button', 'downloadInvoiceAttachmentButton')}
                onClick={handler.handleDownload}
            >
                <span>
                    Download <bdi dir="ltr">{state.name}</bdi>
                </span>
            </button>
            {state.isDamaged && (
                <p role="alert" {...part('invoiceNote', 'error')}>
                    Could not save this file: its content is damaged.
                </p>
            )}
        </>
    )
})
