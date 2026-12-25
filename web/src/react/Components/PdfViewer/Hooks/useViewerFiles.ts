import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type {
    PdfAnnotation,
    PdfFileOptions,
    PdfSource,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import type { ViewerExportParts } from '../Types/viewer.types.ts'
import type { ViewerAnnotation } from '../viewer-annotations.ts'
import type { ViewerForms } from './useViewerForms.ts'
import { downloadBlob, downloadName, printPdf } from '../viewer-files.ts'

export function useViewerFiles(
    pdf: PdfViewerDocument | undefined,
    session: object | undefined,
    source: PdfSource | undefined,
    onError: (error: unknown) => void,
    fileName: string | undefined,
    forms: ViewerForms,
    formFonts: PdfFileOptions['formFonts'],
    annotations: readonly ViewerAnnotation[],
    printTitle: string,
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
        annotations,
        printTitle,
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
            annotations,
            printTitle,
            busy,
        }
    }, [
        pdf,
        source,
        onError,
        fileName,
        forms,
        formFonts,
        annotations,
        printTitle,
        busy,
    ])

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

    /** Resolves with the error when the file could not be written. */
    const run = useCallback(
        async (
            action: 'download' | 'print',
            parts?: ViewerExportParts,
        ): Promise<unknown> => {
            const current = latest.current
            if (!current.pdf || current.busy) return undefined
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
                    annotations: current.annotations.map(
                        ({ annotation }): PdfAnnotation => annotation,
                    ),
                    ...parts,
                })
                if (signal.aborted) return undefined
                if (action === 'download') {
                    const name = downloadName(current.source, current.fileName)
                    const suffix =
                        parts &&
                        (parts.before.length || parts.after.length
                            ? '-merged'
                            : '-pages')
                    downloadBlob(
                        blob,
                        name.replace(/(?=\.pdf$)/i, suffix ?? ''),
                    )
                } else {
                    const lifecycle = printLifecycle.current
                    if (lifecycle && !lifecycle.signal.aborted)
                        printPdf(
                            blob,
                            lifecycle.signal,
                            current.onError,
                            current.printTitle,
                        )
                }
                return undefined
            } catch (error) {
                if (signal.aborted) return undefined
                current.onError(error)
                return error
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
        (parts: ViewerExportParts) => run('download', parts),
        [run],
    )

    return useMemo(
        () => ({ busy, download, print, exportPages }),
        [busy, download, print, exportPages],
    )
}
