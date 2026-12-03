// The render lifecycle behind `usePdf`, free of React so it can be tested
// on its own: wait until the document has stayed unchanged for
// `debounceMs`, render it with a signal, and drop the result when a newer
// document (or unmounting) cancelled it in the meantime.
import type { RenderResult } from '../engine/Types/render-result.ts'
import type {
    PdfRenderSchedule,
    PdfRenderer,
    PdfRendererSource,
    UsePdfState,
} from './Types/preview.ts'

/** The state before the first document. */
export const initialPdfState: UsePdfState = Object.freeze({
    status: 'idle',
    warnings: [],
    diagnostics: [],
})

/** Validates `UsePdfOptions.debounceMs` and applies its default. */
export function debounceDelay(debounceMs: number | undefined): number {
    const delay = debounceMs ?? 200
    if (!(Number.isFinite(delay) && delay >= 0)) {
        throw new RangeError(
            `debounceMs must be a non-negative number of milliseconds; got ${delay}`,
        )
    }
    return delay
}

const resolveRenderer = async (
    engine: PdfRendererSource,
): Promise<PdfRenderer> => (typeof engine === 'function' ? engine() : engine)

/** An object URL for the PDF; the hook revokes it. */
const pdfUrl = (pdf: RenderResult['pdf']): string =>
    URL.createObjectURL(new Blob([pdf], { type: 'application/pdf' }))

/** Releases superseded URLs in the order the renders produced them. */
export function releasePdfUrls(urls: Set<string>, retained?: string): void {
    for (const url of urls) {
        if (url === retained) break
        URL.revokeObjectURL(url)
        urls.delete(url)
    }
}

/** `status` changes; everything else stays (React skips the update). */
export const withStatus =
    (status: UsePdfState['status']) =>
    (state: UsePdfState): UsePdfState =>
        state.status === status ? state : { ...state, status }

const rendered = (result: RenderResult, url: string) => (): UsePdfState => ({
    status: 'done',
    pdf: result.pdf,
    url,
    pageCount: result.pageCount,
    warnings: result.warnings,
    diagnostics: result.diagnostics,
})

const failed =
    (error: unknown) =>
    (state: UsePdfState): UsePdfState => ({ ...state, status: 'failed', error })

/**
 * Renders `document` once it has stayed unchanged for `debounceMs` and
 * reports through `update`. Returns the cancellation: it stops the timer,
 * aborts the render (a worker engine never starts it if it is still
 * waiting) and drops its result.
 */
export function schedulePdfRender({
    document,
    engine,
    debounceMs,
    update,
    onUrlCreated,
}: PdfRenderSchedule): () => void {
    const controller = new AbortController()
    const { signal } = controller
    update(withStatus('rendering'))
    const run = async (): Promise<void> => {
        try {
            const renderer = await resolveRenderer(engine)
            if (signal.aborted) return
            const result = await renderer.renderDetailed(document, { signal })
            if (signal.aborted) return
            const url = pdfUrl(result.pdf)
            onUrlCreated?.(url)
            update(rendered(result, url))
        } catch (error) {
            if (!signal.aborted) update(failed(error))
        }
    }
    const timer = setTimeout(() => {
        void run()
    }, debounceMs)
    return () => {
        clearTimeout(timer)
        controller.abort()
    }
}
