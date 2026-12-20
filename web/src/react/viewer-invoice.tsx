/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { invoiceCss } from './Components/InvoiceView/invoice-styles.ts'
import { InvoiceView } from './Components/InvoiceView/InvoiceView.tsx'
import {
    useViewerInvoice,
    type ViewerInvoiceState,
} from './Hooks/useViewerInvoice.ts'
import type { ViewerInvoiceProps } from './Types/viewer.ts'
import { thumbnailScroll } from './viewer-thumbnail.tsx'

const messages: Readonly<
    Record<Exclude<ViewerInvoiceState['status'], 'ready'>, string>
> = {
    loading: 'Reading the invoice data…',
    absent: 'This PDF contains no invoice data.',
    unsupported: 'The viewer cannot show this kind of invoice data.',
    unreadable: 'The invoice data of this PDF is damaged.',
    failed: 'Could not read the invoice data.',
}

/** Why the tab shows no invoice data; the file is fine in another encoding. */
const messageOf = (
    reading: Exclude<ViewerInvoiceState, { readonly status: 'ready' }>,
): string =>
    reading.status === 'unreadable' && reading.encoding !== undefined
        ? `The invoice data uses the encoding ${reading.encoding}, which is not supported.`
        : messages[reading.status]

/** Shows the invoice that a Factur-X, ZUGFeRD or XRechnung file contains. */
export const ViewerInvoice = memo(function ViewerInvoice({
    part,
    unstyled,
    nonce,
    ...props
}: ViewerInvoiceProps): ReactElement {
    const { state, handler } = useViewerInvoice(props)
    const { invoice: reading } = state
    return (
        <>
            {!unstyled && <style nonce={nonce}>{invoiceCss}</style>}
            <div
                role="region"
                aria-label="Invoice data"
                tabIndex={0}
                {...part('invoicePanel')}
                style={thumbnailScroll}
            >
                {reading.status === 'ready' ? (
                    <InvoiceView
                        part={part}
                        invoice={reading.invoice}
                        pages={state.pages}
                    />
                ) : (
                    <p role="status" {...part('sidebarMessage')}>
                        {messageOf(reading)}
                    </p>
                )}
            </div>
            {reading.file && (
                <div {...part('invoiceFooter')}>
                    <button
                        type="button"
                        {...part('button', 'downloadInvoiceButton')}
                        onClick={handler.handleDownload}
                    >
                        Download XML
                    </button>
                </div>
            )}
        </>
    )
})
