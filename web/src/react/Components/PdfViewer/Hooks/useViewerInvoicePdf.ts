import { useCallback, useEffect, useRef, useState } from 'react'
import type { ViewerLayoutWriter } from '../../../../viewer/Types/document.types.ts'
import type { ViewerInvoiceState } from '../Types/viewer.types.ts'
import { downloadBlob, downloadName } from '../viewer-files.ts'

/**
 * Saves the invoice of an XML source as the PDF of `renderXmlInvoice()`:
 * one at a time, stopped by another document or by leaving the view.
 */
export function useViewerInvoicePdf(
    document: object,
    write: ViewerLayoutWriter | undefined,
    invoice: ViewerInvoiceState,
    onError: (error: unknown) => void,
    locale: string,
) {
    const [writing, setWriting] = useState<object>()
    const request = useRef<AbortController | undefined>(undefined)
    useEffect(
        () => () => {
            request.current?.abort()
            request.current = undefined
        },
        [document],
    )

    const handleDownloadPdf = useCallback(async () => {
        const { file } = invoice
        if (!write || !file || invoice.status !== 'ready' || request.current)
            return
        const controller = new AbortController()
        request.current = controller
        const { signal } = controller
        setWriting(document)
        try {
            // The view loads with the first PDF, the PDF engine in a worker.
            const { xmlInvoiceLayout } =
                await import('../../../../viewer/xml-invoice-layout.ts')
            // The PDF speaks German in a German viewer, and else English.
            const layout = await xmlInvoiceLayout(file, invoice, {
                locale: /^de(?:-|$)/i.test(locale) ? 'de' : 'en',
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
    }, [document, write, invoice, onError, locale])

    return {
        canDownloadPdf: write !== undefined && invoice.status === 'ready',
        isWritingPdf: writing === document,
        handleDownloadPdf: () => void handleDownloadPdf(),
    }
}
