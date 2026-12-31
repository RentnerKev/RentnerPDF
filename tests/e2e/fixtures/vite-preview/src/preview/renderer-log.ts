// Engine sources for the preview that count what `usePdf` and `<PdfPreview>` ask
// of the shared worker engine, so the tests can see debouncing, cancellation and
// renders that did not happen (a revealed Activity).
import type { PdfPreviewRenderer, PdfRenderer } from '@rentnerkev/pdf/react'
import { pdfEngine } from '../pdf/engine.ts'

export interface RendererLog {
    /** Renders that started. */
    started: number
    /** Renders whose signal aborted (a newer document, an unmount). */
    aborted: number
    /** Renders that delivered a PDF or pages. */
    completed: number
}

declare global {
    interface Window {
        previewLog: Record<string, RendererLog>
    }
}

window.previewLog = {}

/** Counts a render in `log`. */
async function counted<Result>(
    log: RendererLog,
    signal: AbortSignal | undefined,
    render: () => Promise<Result>,
): Promise<Result> {
    log.started += 1
    function onAbort(): void {
        log.aborted += 1
    }
    signal?.addEventListener('abort', onAbort, { once: true })
    try {
        const result = await render()
        log.completed += 1
        return result
    } finally {
        // Only aborts while the render runs count.
        signal?.removeEventListener('abort', onAbort)
    }
}

/** An engine factory whose renders are counted under `name`. */
export function loggedEngine(
    name: string,
): () => Promise<PdfRenderer & PdfPreviewRenderer> {
    const log: RendererLog = { started: 0, aborted: 0, completed: 0 }
    window.previewLog[name] = log
    return async () => {
        const engine = await pdfEngine()
        return {
            renderDetailed: (input, options) =>
                counted(log, options?.signal, () =>
                    engine.renderDetailed(input, options),
                ),
            renderPreview: (input, options) =>
                counted(log, options?.signal, () =>
                    engine.renderPreview(input, options),
                ),
        }
    }
}
