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

async function readInvoice(
    document: PdfViewerDocument,
    signal: AbortSignal,
): Promise<ViewerInvoiceState> {
    const file = await document.getInvoiceFile({ signal })
    if (!file) return { status: 'absent' }
    // An empty file has nothing to save either.
    if (!file.xml.size)
        return {
            status: 'unreadable',
            reason: 'syntax',
            message: 'The invoice file is empty',
        }
    const bytes = new Uint8Array(await file.xml.arrayBuffer())
    const wasm = invoiceWasmUrlOf(document)
    return { ...(await readXmlInvoiceFrom(wasm, bytes)), file }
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
        const load = async () => {
            try {
                const next = await readInvoice(document, signal)
                if (!signal.aborted) setResult({ document, invoice: next })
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
