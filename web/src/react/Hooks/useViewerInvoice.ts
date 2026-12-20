import { useCallback, useEffect, useState } from 'react'
import { readXmlInvoiceFrom } from '../../invoice/read-xml-invoice.ts'
import type { XmlInvoiceReading } from '../../invoice/Types/xml-invoice.ts'
import { invoiceWasmUrlOf } from '../../viewer/client.ts'
import type { PdfInvoiceFile, PdfViewerDocument } from '../../viewer/core.ts'
import { downloadBlob, safeFileName } from '../viewer-files.ts'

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
    document: PdfViewerDocument,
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
        const wasm = invoiceWasmUrlOf(document)
        const reading = await readXmlInvoiceFrom(wasm, bytes, {}, signal)
        return { invoice: { ...reading, file } }
    } catch (error) {
        // Without the reader, the original XML can still be saved.
        return { invoice: { status: 'failed', file }, failure: { error } }
    }
}

export function useViewerInvoice(
    document: PdfViewerDocument,
    onError: (error: unknown) => void,
) {
    const [result, setResult] = useState<{
        readonly document: PdfViewerDocument
        readonly invoice: ViewerInvoiceState
    }>()
    const invoice = result?.document === document ? result.invoice : loading
    const { file } = invoice

    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        const showFile = (file: PdfInvoiceFile) => {
            if (!signal.aborted)
                setResult({ document, invoice: { status: 'loading', file } })
        }
        const load = async () => {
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

    return { state: { invoice }, handler: { handleDownload } }
}
