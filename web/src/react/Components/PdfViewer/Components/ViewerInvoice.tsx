/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { invoiceCss } from '../../InvoiceView/invoice-styles.ts'
import { InvoiceView } from '../../InvoiceView/InvoiceView.tsx'
import {
    useViewerInvoice,
    type ViewerInvoiceState,
} from '../Hooks/useViewerInvoice.ts'
import { useViewerCover } from '../Hooks/useViewerCover.ts'
import type { ViewerInvoiceProps } from '../Types/viewer.types.ts'
import type { ViewerText } from '../Types/viewer-language.types.ts'
import { thumbnailScroll } from './ViewerThumbnail.tsx'

/**
 * Why the tab shows no invoice data. The view of an XML source speaks of its
 * file, which is its own invoice and so never absent.
 */
function messageOf(
    reading: Exclude<ViewerInvoiceState, { readonly status: 'ready' }>,
    isSource: boolean,
    text: ViewerText,
): string {
    switch (reading.status) {
        case 'loading':
            return isSource
                ? text('xmlLoading', 'Reading the XML file…')
                : text('invoiceLoading', 'Reading the invoice data…')
        case 'absent':
            return text('invoiceAbsent', 'This PDF contains no invoice data.')
        case 'unsupported':
            return isSource
                ? text(
                      'xmlUnsupported',
                      'This XML file contains no invoice that the viewer can show.',
                  )
                : text(
                      'invoiceUnsupported',
                      'The viewer cannot show this kind of invoice data.',
                  )
        case 'failed':
            return isSource
                ? text('xmlFailed', 'Could not read the XML file.')
                : text('invoiceFailed', 'Could not read the invoice data.')
        case 'unreadable': {
            // The file is fine in another encoding.
            const { encoding } = reading
            if (encoding === undefined)
                return isSource
                    ? text('xmlDamaged', 'This XML file is damaged.')
                    : text(
                          'invoiceDamaged',
                          'The invoice data of this PDF is damaged.',
                      )
            return isSource
                ? text(
                      'xmlEncoding',
                      `This XML file uses the encoding ${encoding}, which is not supported.`,
                      encoding,
                  )
                : text(
                      'invoiceEncoding',
                      `The invoice data uses the encoding ${encoding}, which is not supported.`,
                      encoding,
                  )
        }
    }
}

/**
 * Shows the invoice that a Factur-X, ZUGFeRD or XRechnung file contains, in
 * the tab beside the pages or in their place for an XML source.
 */
export const ViewerInvoice = memo(function ViewerInvoice(
    props: ViewerInvoiceProps,
): ReactElement {
    const { part, unstyled, nonce, onError, isSource = false } = props
    const { text } = part
    const { state, handler } = useViewerInvoice(props)
    const panel = useViewerCover(
        props.isSource ? undefined : props.cover,
        !props.isSource && props.isHidden,
    )
    const { invoice: reading } = state
    return (
        <>
            {!unstyled && <style nonce={nonce}>{invoiceCss}</style>}
            <div
                ref={panel}
                role="region"
                aria-label={text('invoicePanel', 'Invoice data')}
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
                        {messageOf(reading, isSource, text)}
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
                        {text('downloadInvoiceButton', 'Download XML')}
                    </button>
                    {state.canDownloadPdf && (
                        <button
                            type="button"
                            {...part('button', 'downloadInvoicePdfButton')}
                            disabled={state.isWritingPdf}
                            aria-busy={state.isWritingPdf}
                            onClick={handler.handleDownloadPdf}
                        >
                            {text('downloadInvoicePdfButton', 'Download PDF')}
                        </button>
                    )}
                </div>
            )}
        </>
    )
})
