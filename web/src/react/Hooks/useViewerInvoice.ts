import { useCallback, useEffect, useRef, useState } from 'react'
import type { XmlInvoiceReading } from '../../invoice/Types/xml-invoice.ts'
import type { PdfInvoiceFile } from '../../viewer/core.ts'
import {
    layoutWriter,
    type ViewerInvoiceDocument,
} from '../../viewer/document.ts'
import { readDocumentInvoice } from '../../viewer/read-invoice.ts'
import { downloadBlob, downloadName, safeFileName } from '../viewer-files.ts'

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

export function useViewerInvoice(
    document: ViewerInvoiceDocument,
    onError: (error: unknown) => void,
) {
    const [result, setResult] = useState<{
        readonly document: ViewerInvoiceDocument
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

    const write = document[layoutWriter]
    const [writing, setWriting] = useState<ViewerInvoiceDocument>()
    const request = useRef<AbortController | undefined>(undefined)
    // Another document or leaving the view stops its PDF.
    useEffect(
        () => () => {
            request.current?.abort()
            request.current = undefined
        },
        [document],
    )

    const handleDownloadPdf = useCallback(async () => {
        if (!write || !file || invoice.status !== 'ready' || request.current)
            return
        const controller = new AbortController()
        request.current = controller
        const { signal } = controller
        setWriting(document)
        try {
            // The view loads with the first PDF, the PDF engine in a worker.
            const { xmlInvoiceLayout } =
                await import('../../viewer/xml-invoice-layout.ts')
            // The PDF speaks the language of the viewer.
            const layout = await xmlInvoiceLayout(file, invoice, {
                locale: 'en',
                signal,
            })
            const pdf = await write(layout, { signal })
            if (!signal.aborted)
                downloadBlob(
                    pdf,
                    downloadName(undefined, file.name.replace(/\.xml$/i, '')),
                )
        } catch (error) {
            if (!signal.aborted) onError(error)
        } finally {
            if (request.current === controller) {
                request.current = undefined
                setWriting(undefined)
            }
        }
    }, [document, write, file, invoice, onError])

    return {
        state: {
            invoice,
            canDownloadPdf: write !== undefined && invoice.status === 'ready',
            isWritingPdf: writing === document,
        },
        handler: {
            handleDownload,
            handleDownloadPdf: () => void handleDownloadPdf(),
        },
    }
}
