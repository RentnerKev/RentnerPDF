// The start of the viewer ahead of its code. A route imports this module
// into the first bundle of an app, so it stays apart from the viewer itself.
import { subscribeAbort } from '../engine/abort.ts'
import { resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { headSize } from './limits.ts'
import { createWorker, prepareEngine } from './startup.ts'
import type { ViewerWorker } from './Types/protocol.types.ts'
import type { PreloadPdfViewerOptions } from './Types/viewer.types.ts'

/** How long a worker and the start of a PDF wait for a viewer. */
const keepMs = 30_000

type Timer = ReturnType<typeof setTimeout>
interface HeldWorker {
    readonly timer: Timer
    readonly base: string | undefined
    readonly worker: ViewerWorker
    /** The URL of the only viewer it waits for, whose file may be XML. */
    expectedFor: string | undefined
}
interface HeldDownload {
    readonly timer: Timer
    readonly url: string
    readonly ranged: boolean
    readonly controller: AbortController
    /** Without a value, the viewer sends its own request. */
    readonly response: Promise<Response | undefined>
    /** Ends the wait for the signals of the calls. */
    readonly cleanups: (() => void)[]
}
let heldWorker: HeldWorker | undefined
let heldDownload: HeldDownload | undefined

function dropWorker(): void {
    clearTimeout(heldWorker?.timer)
    heldWorker?.worker.terminate()
    heldWorker = undefined
}

/** The download no longer waits here: nothing drops it any more. */
function releaseDownload(): HeldDownload | undefined {
    const held = heldDownload
    heldDownload = undefined
    clearTimeout(held?.timer)
    for (const cleanup of held?.cleanups ?? []) cleanup()
    return held
}

function dropDownload(): void {
    releaseDownload()?.controller.abort()
}

function holdWorker(
    base: string | undefined,
    expectedFor?: string,
): ViewerWorker {
    if (heldWorker && heldWorker.base !== base) dropWorker()
    if (!heldWorker) {
        const worker = createWorker(base)
        heldWorker = {
            timer: setTimeout(dropWorker, keepMs),
            base,
            worker,
            expectedFor,
        }
        // The viewer starts another worker, which reports the error.
        worker.addEventListener('error', (event) => {
            if (heldWorker?.worker !== worker) return
            event.preventDefault?.()
            dropWorker()
        })
    }
    if (expectedFor === undefined) heldWorker.expectedFor = undefined
    return heldWorker.worker
}

/** The headers of the first request for a PDF. */
export const firstRange = {
    headers: { Range: `bytes=0-${headSize - 1}` },
} as const

async function request(
    url: string,
    ranged: boolean,
    signal: AbortSignal,
): Promise<Response | undefined> {
    try {
        const response = await fetch(url, {
            signal,
            ...(ranged && firstRange),
        })
        if (response.ok) return response
        await response.body?.cancel()
    } catch {
        // The viewer asks again and reports the error.
    }
    return undefined
}

function holdDownload(
    source: string | URL,
    ranged: boolean,
    signal: AbortSignal | undefined,
): void {
    if (signal?.aborted) return
    const { document } = globalThis as {
        readonly document?: { readonly baseURI: string }
    }
    const url = new URL(source, document?.baseURI)
    if (url.protocol !== 'https:' && url.protocol !== 'http:') return
    if (heldDownload?.url !== url.href || heldDownload.ranged !== ranged) {
        dropDownload()
        const controller = new AbortController()
        heldDownload = {
            timer: setTimeout(dropDownload, keepMs),
            url: url.href,
            ranged,
            controller,
            response: request(url.href, ranged, controller.signal),
            cleanups: [],
        }
    }
    if (signal) heldDownload.cleanups.push(subscribeAbort(signal, dropDownload))
}

/**
 * Starts the worker and the file of a viewer that renders for the first time.
 * It opens the file in an effect, after the browser has built the page. What
 * waits for another viewer stays: this one then starts its own in the effect.
 */
export function expectViewer(
    url: string,
    ranged: boolean,
    base: string | undefined,
): void {
    if ((globalThis as { document?: unknown }).document === undefined) return
    if (!heldDownload) holdDownload(url, ranged, undefined)
    if (!heldWorker) holdWorker(base, url)
}

/** Drops the worker of `expectViewer()`, because the file at `url` is XML. */
export function dropExpectedWorker(
    url: string,
    base: string | undefined,
): void {
    if (heldWorker?.expectedFor === url && heldWorker.base === base)
        dropWorker()
}

/** Hands over the worker that waits for a viewer with these files. */
export function takeWorker(base: string | undefined): ViewerWorker | undefined {
    if (heldWorker?.base !== base) return undefined
    const held = heldWorker
    heldWorker = undefined
    clearTimeout(held?.timer)
    return held?.worker
}

/** Hands over the first response for a PDF, once. */
export async function takeResponse(
    url: string,
    ranged: boolean,
    signal: AbortSignal | undefined,
): Promise<Response | undefined> {
    if (heldDownload?.url !== url || heldDownload.ranged !== ranged)
        return undefined
    const { controller, response } = heldDownload
    releaseDownload()
    const unsubscribe =
        signal && subscribeAbort(signal, () => controller.abort(signal.reason))
    try {
        return await response
    } finally {
        unsubscribe?.()
    }
}

/**
 * Loads what `PdfViewer` and `openPdf()` need for a PDF before they are
 * there: the worker, the engine and, with a URL, the start of the file. Call
 * it in the loader of a route or when the pointer is over a link. The next
 * viewer with the same URL and options takes over what has arrived.
 *
 * It returns at once and never fails: the viewer loads again what is missing
 * and reports the error. What no viewer uses within 30 seconds is dropped,
 * except for the engine. On a server, it does nothing.
 *
 * The viewer shows the file as it was at the time of this call. Abort
 * `signal` when that is no longer right, such as when the user signs out.
 *
 * ```ts
 * import { preloadPdfViewer } from '@rentnerkev/pdf/viewer'
 *
 * link.addEventListener('pointerenter', () => preloadPdfViewer('/invoice.pdf'))
 * ```
 */
export function preloadPdfViewer(
    source?: string | URL,
    {
        assetBaseUrl,
        rangeRequests = true,
        signal,
    }: PreloadPdfViewerOptions = {},
): void {
    if ((globalThis as { document?: unknown }).document === undefined) return
    try {
        const base = resolveAssetBaseUrl(assetBaseUrl)
        if (source !== undefined) holdDownload(source, rangeRequests, signal)
        prepareEngine(holdWorker(base), 'pdf', base)
    } catch {
        // For example an invalid URL, which the viewer reports.
    }
}
