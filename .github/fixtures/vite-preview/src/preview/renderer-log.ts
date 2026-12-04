// Engine sources for the preview that count what `usePdf` asks of the
// shared worker engine, so the tests can see debouncing, cancellation and
// renders that did not happen (a revealed Activity).
import type { PdfRenderer } from '@rentnerkev/pdf/react'
import { pdfEngine } from '../pdf/engine.ts'

export interface RendererLog {
    /** Renders `usePdf` started. */
    started: number
    /** Renders whose signal aborted (a newer document, an unmount). */
    aborted: number
    /** Renders that delivered a PDF. */
    completed: number
}

declare global {
    interface Window {
        previewLog: Record<string, RendererLog>
    }
}

window.previewLog = {}

/** An engine factory for `usePdf` whose renders are counted under `name`. */
export function loggedEngine(name: string): () => Promise<PdfRenderer> {
    const log: RendererLog = { started: 0, aborted: 0, completed: 0 }
    window.previewLog[name] = log
    return async () => {
        const engine = await pdfEngine()
        return {
            renderDetailed: async (input, options) => {
                log.started += 1
                const signal = options?.signal
                const onAbort = (): void => {
                    log.aborted += 1
                }
                signal?.addEventListener('abort', onAbort, { once: true })
                try {
                    const result = await engine.renderDetailed(input, options)
                    log.completed += 1
                    return result
                } finally {
                    // Only aborts while the render runs count.
                    signal?.removeEventListener('abort', onAbort)
                }
            },
        }
    }
}
