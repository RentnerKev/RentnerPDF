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

/** What the tab says about a PDF, and the view of an XML source about it. */
const messages: Readonly<
    Record<
        Exclude<ViewerInvoiceState['status'], 'ready'>,
        readonly [tab: string, source: string]
    >
> = {
    loading: ['Reading the invoice data…', 'Reading the XML file…'],
    // An XML source is its own invoice file, so it is never absent.
    absent: ['This PDF contains no invoice data.', ''],
    unsupported: [
        'The viewer cannot show this kind of invoice data.',
        'This XML file contains no invoice that the viewer can show.',
    ],
    unreadable: [
        'The invoice data of this PDF is damaged.',
        'This XML file is damaged.',
    ],
    failed: [
        'Could not read the invoice data.',
        'Could not read the XML file.',
    ],
}

/** Why the tab shows no invoice data; the file is fine in another encoding. */
const messageOf = (
    reading: Exclude<ViewerInvoiceState, { readonly status: 'ready' }>,
    isSource: boolean,
): string =>
    reading.status === 'unreadable' && reading.encoding !== undefined
        ? `${isSource ? 'This XML file uses' : 'The invoice data uses'} the encoding ${reading.encoding}, which is not supported.`
        : messages[reading.status][isSource ? 1 : 0]

/**
 * Shows the invoice that a Factur-X, ZUGFeRD or XRechnung file contains, in
 * the tab beside the pages or in their place for an XML source.
 */
export const ViewerInvoice = memo(function ViewerInvoice(
    props: ViewerInvoiceProps,
): ReactElement {
    const { part, unstyled, nonce, onError, isSource = false } = props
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
                        validation={state.validation}
                        unstyled={unstyled}
                        nonce={nonce}
                        onError={onError}
                    />
                ) : (
                    <p
                        role="status"
                        {...part(isSource ? 'message' : 'sidebarMessage')}
                    >
                        {messageOf(reading, isSource)}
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
                    {state.canDownloadPdf && (
                        <button
                            type="button"
                            {...part('button', 'downloadInvoicePdfButton')}
                            disabled={state.isWritingPdf}
                            aria-busy={state.isWritingPdf}
                            onClick={handler.handleDownloadPdf}
                        >
                            Download PDF
                        </button>
                    )}
                </div>
            )}
        </>
    )
})
