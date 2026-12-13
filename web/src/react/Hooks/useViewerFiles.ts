import { useEffect, useRef, useState } from 'react'
import type { PdfSource, PdfViewerDocument } from '../../viewer/core.ts'
import type { ViewerForms } from './useViewerForms.ts'
import { downloadName, downloadPdf, printPdf } from '../viewer-files.ts'

export function useViewerFiles(
    pdf: PdfViewerDocument | undefined,
    source: PdfSource,
    onError: (error: unknown) => void,
    fileName: string | undefined,
    forms: ViewerForms,
) {
    const [busy, setBusy] = useState(false)
    const request = useRef<AbortController | undefined>(undefined)
    useEffect(() => {
        setBusy(false)
        return () => {
            request.current?.abort()
            request.current = undefined
        }
    }, [pdf])
    const run = async (action: 'download' | 'print') => {
        if (!pdf || busy) return
        request.current?.abort()
        const controller = new AbortController()
        request.current = controller
        const { signal } = controller
        setBusy(true)
        try {
            const blob = await pdf.getPdfBlob({
                signal,
                formValues: forms.values,
            })
            if (signal.aborted) return
            if (action === 'download')
                downloadPdf(blob, downloadName(source, fileName))
            else printPdf(blob, signal, onError)
        } catch (error) {
            if (!signal.aborted) onError(error)
        } finally {
            if (!signal.aborted) setBusy(false)
        }
    }
    return {
        busy,
        download: () => {
            void run('download')
        },
        print: () => {
            void run('print')
        },
    }
}
