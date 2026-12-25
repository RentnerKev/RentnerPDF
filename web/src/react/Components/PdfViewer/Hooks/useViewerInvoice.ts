import { useCallback, useEffect, useMemo, useState } from 'react'
import type { XmlInvoiceReading } from '../../../../invoice/Types/xml-invoice.types.ts'
import type { PdfInvoiceFile } from '../../../../viewer/core.ts'
import { layoutWriter } from '../../../../viewer/internal-document.ts'
import type { ViewerInvoiceDocument } from '../../../../viewer/Types/document.types.ts'
import { readDocumentInvoice } from '../../../../viewer/read-invoice.ts'
import type { InvoicePages } from '../../InvoiceView/Types/invoice-comparison.types.ts'
import type { ViewerInvoiceProps } from '../Types/viewer.types.ts'
import { downloadBlob, downloadName, safeFileName } from '../viewer-files.ts'
import { useViewerInvoicePdf } from './useViewerInvoicePdf.ts'
import { useViewerInvoiceValidation } from './useViewerInvoiceValidation.ts'

/** What the reader of the PDF learns about its invoice data. */
export type ViewerInvoiceState = { readonly file?: PdfInvoiceFile } & (
    XmlInvoiceReading | { readonly status: 'loading' | 'absent' | 'failed' }
)

const loading: ViewerInvoiceState = { status: 'loading' }

/** The state of the invoice and, if the reader failed, why. */
interface InvoiceOutcome {
    readonly invoice: ViewerInvoiceState
    readonly failure?: { readonly error: unknown }
}

async function readInvoice(
    document: ViewerInvoiceDocument,
    signal: AbortSignal,
    onFile: (file: PdfInvoiceFile) => void,
): Promise<InvoiceOutcome> {
    const file = await document.getInvoiceFile({ signal })
    if (!file) return { invoice: { status: 'absent' } }
    // An empty file has nothing to save either.
    if (!file.xml.size)
        return {
            invoice: {
                status: 'unreadable',
                reason: 'syntax',
                message: 'The invoice file is empty',
            },
        }
    // The XML can be saved while the reader loads.
    onFile(file)
    try {
        const bytes = new Uint8Array(await file.xml.arrayBuffer())
        const reading = await readDocumentInvoice(document, bytes, signal)
        return { invoice: { ...reading, file } }
    } catch (error) {
        // Without the reader, the original XML can still be saved.
        return { invoice: { status: 'failed', file }, failure: { error } }
    }
}

export function useViewerInvoice(props: ViewerInvoiceProps) {
    const { document, onError } = props
    // An XML source has no pages to compare the invoice with.
    const tab = props.isSource ? undefined : props
    const pageDocument = tab?.document
    const goToPage = tab?.goToPage
    const onMarks = tab?.onMarks
    const [result, setResult] = useState<{
        readonly document: ViewerInvoiceDocument
        readonly invoice: ViewerInvoiceState
    }>()
    const invoice = result?.document === document ? result.invoice : loading
    const { file } = invoice

    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        function showFile(file: PdfInvoiceFile) {
            if (!signal.aborted)
                setResult({ document, invoice: { status: 'loading', file } })
        }
        async function load() {
            try {
                const { invoice: next, failure } = await readInvoice(
                    document,
                    signal,
                    showFile,
                )
                if (signal.aborted) return
                setResult({ document, invoice: next })
                if (failure) onError(failure.error)
            } catch (error) {
                if (signal.aborted) return
                setResult({ document, invoice: { status: 'failed' } })
                onError(error)
            }
        }
        void load()
        return () => controller.abort()
    }, [document, onError])

    const handleDownload = useCallback(() => {
        if (file) downloadBlob(file.xml, safeFileName(file.name))
    }, [file])

    // The view compares the invoice with the pages of the document.
    const pages = useMemo<InvoicePages | undefined>(
        () =>
            pageDocument && goToPage && onMarks
                ? { document: pageDocument, goToPage, onMarks, onError }
                : undefined,
        [pageDocument, goToPage, onMarks, onError],
    )
    // Only an XML source becomes a PDF; a document already is one.
    const pdf = useViewerInvoicePdf(
        document,
        props.isSource ? props.document[layoutWriter] : undefined,
        invoice,
        onError,
        props.part.text.locale,
    )
    const validation = useViewerInvoiceValidation(
        document,
        invoice,
        onError,
        // The report of a PDF is named after it, as its download is.
        tab && downloadName(tab.source, tab.fileName),
    )

    return {
        state: {
            invoice,
            pages,
            validation,
            canDownloadPdf: pdf.canDownloadPdf,
            isWritingPdf: pdf.isWritingPdf,
        },
        handler: { handleDownload, handleDownloadPdf: pdf.handleDownloadPdf },
    }
}
