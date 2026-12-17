import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type {
    PdfFileOptions,
    PdfSource,
    PdfViewerDocument,
} from '../../viewer/core.ts'
import type { ViewerForms } from './useViewerForms.ts'
import { downloadName, downloadPdf, printPdf } from '../viewer-files.ts'

export function useViewerFiles(
    pdf: PdfViewerDocument | undefined,
    session: object | undefined,
    source: PdfSource | undefined,
    onError: (error: unknown) => void,
    fileName: string | undefined,
    forms: ViewerForms,
    formFonts: PdfFileOptions['formFonts'],
) {
    const [busy, setBusy] = useState(false)
    const request = useRef<AbortController | undefined>(undefined)
    const printLifecycle = useRef<AbortController | undefined>(undefined)
    const latest = useRef({
        pdf,
        source,
        onError,
        fileName,
        forms,
        formFonts,
        busy,
    })
    useLayoutEffect(() => {
        latest.current = {
            pdf,
            source,
            onError,
            fileName,
            forms,
            formFonts,
            busy,
        }
    }, [pdf, source, onError, fileName, forms, formFonts, busy])

    useLayoutEffect(() => {
        setBusy(false)
        const lifecycle = new AbortController()
        printLifecycle.current = lifecycle
        return () => {
            request.current?.abort()
            request.current = undefined
            lifecycle.abort()
            if (printLifecycle.current === lifecycle)
                printLifecycle.current = undefined
        }
    }, [session])

    const run = useCallback(async (action: 'download' | 'print') => {
        const current = latest.current
        if (!current.pdf || current.busy) return
        request.current?.abort()
        const controller = new AbortController()
        request.current = controller
        const { signal } = controller
        setBusy(true)
        try {
            const blob = await current.pdf.getPdfBlob({
                signal,
                formValues: current.forms.values,
                formFonts: current.formFonts,
            })
            if (signal.aborted) return
            if (action === 'download') {
                downloadPdf(
                    blob,
                    downloadName(current.source, current.fileName),
                )
            } else {
                const lifecycle = printLifecycle.current
                if (lifecycle && !lifecycle.signal.aborted)
                    printPdf(blob, lifecycle.signal, current.onError)
            }
        } catch (error) {
            if (!signal.aborted) current.onError(error)
        } finally {
            if (!signal.aborted) setBusy(false)
        }
    }, [])

    const download = useCallback(() => {
        void run('download')
    }, [run])

    const print = useCallback(() => {
        void run('print')
    }, [run])

    return useMemo(() => ({ busy, download, print }), [busy, download, print])
}
