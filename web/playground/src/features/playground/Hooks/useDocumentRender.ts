import { type PdfStatus, usePdf } from '@rentnerkev/pdf/react'
import { useMemo } from 'react'
import { rendererForSource, renderTime } from '../../../lib/document/engine.ts'
import { errorProblem, resultProblems } from '../../../lib/document/problems.ts'
import type {
    DocumentModuleState,
    DocumentRenderHandler,
    DocumentRenderState,
    RenderStatus,
} from '../Types/playground.ts'
import { useDocumentModule } from './useDocumentModule.ts'

const statusOf = (
    moduleStatus: DocumentModuleState['status'],
    pdfStatus: PdfStatus,
): RenderStatus => {
    switch (moduleStatus) {
        case 'idle':
            return 'loading'
        case 'loading':
            return 'rendering'
        case 'failed':
            return 'failed'
        case 'ready':
            return pdfStatus === 'done' || pdfStatus === 'failed'
                ? pdfStatus
                : 'rendering'
    }
}

/**
 * Turns `source` into a document on the page and renders it in the Web
 * Worker with `usePdf`, so the editor stays responsive. The latest PDF
 * stays visible while newer input fails.
 */
export function useDocumentRender(): {
    state: DocumentRenderState
    handler: DocumentRenderHandler
} {
    const {
        state: module,
        handler: { handleCancel, handleSchedule },
    } = useDocumentModule()
    const { signal } = module
    const engine = useMemo(() => rendererForSource(signal), [signal])
    // The editor schedules transpilation; render each new document at once.
    const { state: pdf } = usePdf(module.document, {
        engine,
        debounceMs: 0,
    })
    const { diagnostics, error, warnings } = pdf
    const pdfStatus =
        pdf.status === 'failed' && signal?.aborted && error === signal.reason
            ? 'rendering'
            : pdf.status
    const pdfProblems = useMemo(
        () => resultProblems({ diagnostics, warnings }),
        [diagnostics, warnings],
    )
    const problems = useMemo(
        () => (pdfStatus === 'failed' ? [errorProblem(error)] : pdfProblems),
        [error, pdfProblems, pdfStatus],
    )

    return {
        state: {
            status: statusOf(module.status, pdfStatus),
            problems: module.status === 'failed' ? module.problems : problems,
            ...(pdf.pdf === undefined
                ? {}
                : {
                      stats: {
                          pageCount: pdf.pageCount ?? 0,
                          bytes: pdf.pdf.byteLength,
                          milliseconds: renderTime(pdf.pdf),
                          backend: 'wasm',
                      },
                  }),
            ...(pdf.url === undefined ? {} : { pdfUrl: pdf.url }),
        },
        handler: { handleCancel, handleSchedule },
    }
}
