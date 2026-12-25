import { type PdfStatus, usePdf } from '@rentnerkev/pdf/react'
import { useMemo } from 'react'
import { playgroundRenderer, renderTime } from '../../../lib/document/engine.ts'
import { errorProblem, resultProblems } from '../../../lib/document/problems.ts'
import type {
    DocumentModuleState,
    DocumentRenderHandler,
    DocumentRenderState,
    RenderStatus,
} from '../Types/playground.types.ts'
import { useDocumentModule } from './useDocumentModule.ts'

const statusOf = (
    moduleStatus: DocumentModuleState['status'],
    pdfStatus: PdfStatus,
): RenderStatus => {
    switch (moduleStatus) {
        case 'idle':
        case 'loading':
        case 'failed':
            return moduleStatus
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
    // Keep the worker renderer stable. The input's signal covers edits
    // during compilation and usePdf covers replacement and unmounting.
    const { state: pdf } = usePdf(module.document, {
        engine: playgroundRenderer,
        debounceMs: 0,
    })
    const { diagnostics, error, warnings } = pdf
    const { signal, origin } = module
    const pdfStatus =
        pdf.status === 'failed' && signal?.aborted && error === signal.reason
            ? 'rendering'
            : pdf.status
    const pdfProblems = useMemo(
        () => resultProblems({ diagnostics, warnings }),
        [diagnostics, warnings],
    )
    const problems = useMemo(
        () =>
            pdfStatus === 'failed'
                ? [errorProblem(error, origin)]
                : pdfProblems,
        [error, origin, pdfProblems, pdfStatus],
    )

    return {
        state: {
            status: statusOf(module.status, pdfStatus),
            problems: module.status === 'failed' ? module.problems : problems,
            ...(module.files === undefined ? {} : { files: module.files }),
            ...(pdf.pdf === undefined
                ? {}
                : {
                      pdf: pdf.pdf,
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
