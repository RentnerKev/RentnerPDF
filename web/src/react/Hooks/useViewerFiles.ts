import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { PageSelection } from '../../engine/Types/page-export.ts'
import type { PdfSource, PdfViewerDocument } from '../../viewer/core.ts'
import type { ViewerForms } from './useViewerForms.ts'
import { downloadName, downloadPdf, printPdf } from '../viewer-files.ts'

export function useViewerFiles(
    pdf: PdfViewerDocument | undefined,
    session: object | undefined,
    source: PdfSource | undefined,
    onError: (error: unknown) => void,
    fileName: string | undefined,
    forms: ViewerForms,
) {
    const [busy, setBusy] = useState(false)
    const request = useRef<AbortController | undefined>(undefined)
    const printLifecycle = useRef<AbortController | undefined>(undefined)
    const latest = useRef({ pdf, source, onError, fileName, forms, busy })
    useLayoutEffect(() => {
        latest.current = { pdf, source, onError, fileName, forms, busy }
    }, [pdf, source, onError, fileName, forms, busy])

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

    /** Resolves to `false` when the file could not be written. */
    const run = useCallback(
        async (
            action: 'download' | 'print',
            pages?: readonly PageSelection[],
        ): Promise<boolean> => {
            const current = latest.current
            if (!current.pdf || current.busy) return true
            request.current?.abort()
            const controller = new AbortController()
            request.current = controller
            const { signal } = controller
            setBusy(true)
            try {
                const blob = await current.pdf.getPdfBlob({
                    signal,
                    formValues: current.forms.values,
                    pages,
                })
                if (signal.aborted) return true
                if (action === 'download') {
                    const name = downloadName(current.source, current.fileName)
                    downloadPdf(
                        blob,
                        pages ? name.replace(/(?=\.pdf$)/i, '-pages') : name,
                    )
                } else {
                    const lifecycle = printLifecycle.current
                    if (lifecycle && !lifecycle.signal.aborted)
                        printPdf(blob, lifecycle.signal, current.onError)
                }
                return true
            } catch (error) {
                if (!signal.aborted) current.onError(error)
                return signal.aborted
            } finally {
                if (!signal.aborted) setBusy(false)
            }
        },
        [],
    )

    const download = useCallback(() => {
        void run('download')
    }, [run])

    const print = useCallback(() => {
        void run('print')
    }, [run])

    const exportPages = useCallback(
        (pages: readonly PageSelection[]) => run('download', pages),
        [run],
    )

    return useMemo(
        () => ({ busy, download, print, exportPages }),
        [busy, download, print, exportPages],
    )
}
