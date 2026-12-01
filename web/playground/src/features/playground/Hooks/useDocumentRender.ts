import { type UsePdfState, usePdf } from '@rentnerkev/pdf/react'
import { playgroundRenderer, renderTime } from '../../../lib/document/engine.ts'
import { errorProblem, resultProblems } from '../../../lib/document/problems.ts'
import type {
    DocumentModuleState,
    DocumentRenderState,
    RenderStatus,
} from '../Types/playground.ts'
import { useDocumentModule } from './useDocumentModule.ts'

const statusOf = (
    module: DocumentModuleState,
    pdf: UsePdfState,
): RenderStatus => {
    switch (module.status) {
        case 'idle':
            return 'loading'
        case 'loading':
            return 'rendering'
        case 'failed':
            return 'failed'
        case 'ready':
            return pdf.status === 'done' || pdf.status === 'failed'
                ? pdf.status
                : 'rendering'
    }
}

/**
 * Turns `source` into a document on the page and renders it in the Web
 * Worker with `usePdf`, so the editor stays responsive. The latest PDF
 * stays visible while newer input fails.
 */
export function useDocumentRender(source: string): DocumentRenderState {
    const module = useDocumentModule(source)
    // The source is debounced already; render each new document at once.
    const { state: pdf } = usePdf(module.document, {
        engine: playgroundRenderer,
        debounceMs: 0,
    })
    const status = statusOf(module, pdf)
    const problems =
        module.status === 'failed'
            ? module.problems
            : pdf.status === 'failed'
              ? [errorProblem(pdf.error)]
              : resultProblems(pdf)

    return {
        status,
        problems,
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
    }
}
