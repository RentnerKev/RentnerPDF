import {
    abortedError,
    subscribeAbort,
    raceAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { errorMessage, RentnerPdfError } from '../engine/errors.ts'
import { PdfPasswordError, ViewerClient } from './client-worker.ts'
import { createDocument } from './document.ts'
import { dropExpectedWorker, expectViewer } from './preload.ts'
import { resolvePdfUrl, snapshot } from './source.ts'
import { startEngine, stopEngine } from './startup.ts'
import type { ViewerXmlFile, ViewerXmlInput } from './Types/document.types.ts'
import type {
    OpenPdfErrorOptions,
    OpenPdfOptions,
    PdfSource,
    PdfViewerDocument,
} from './Types/viewer.types.ts'
import { isXmlHead } from '../engine/xml-head.ts'

/**
 * The invoice reader for the invoice tab: under `assetBaseUrl`, or the copy
 * that bundlers emit next to the viewer's files for this literal URL. The
 * worker reads with its own copy where the page cannot instantiate it.
 */
function invoiceWasmUrl(base: string | undefined): URL {
    if (base !== undefined)
        return assetUrl('wasm/pkg/rentnerpdf_invoice.wasm', base)
    return new URL('../wasm/pkg/rentnerpdf_invoice.wasm', import.meta.url)
}

/**
 * Opens a browser viewer backed by a dedicated Rust/WASM worker. Pass a URL,
 * File, Blob, PDF bytes or `{ document }` to lay out RentnerPDF input once and paint pages
 * directly from the display list. Call `close()` when finished.
 *
 * ```ts
 * import { openPdf } from '@rentnerkev/pdf/viewer/core'
 *
 * const pdf = await openPdf('/invoice.pdf')
 * try {
 *     const { rgba, width, height } = await pdf.renderPage(0, { scale: 1.5 })
 *     context.putImageData(new ImageData(rgba, width, height), 0, 0)
 * } finally {
 *     pdf.close()
 * }
 * ```
 *
 * With `onError`, it needs no `try`: a wrong password or a broken file calls
 * the function, and the result is `undefined`.
 */
export function openPdf(
    source: PdfSource,
    options?: OpenPdfOptions & { readonly onError?: undefined },
): Promise<PdfViewerDocument>
export function openPdf(
    source: PdfSource,
    options: OpenPdfOptions & Partial<OpenPdfErrorOptions>,
): Promise<PdfViewerDocument | undefined>
// Again, because `ReturnType` and `Parameters` read the last signature.
export function openPdf(
    source: PdfSource,
    options?: OpenPdfOptions & { readonly onError?: undefined },
): Promise<PdfViewerDocument>
export function openPdf(
    source: PdfSource,
    options: OpenPdfOptions & Partial<OpenPdfErrorOptions> = {},
): Promise<PdfViewerDocument | undefined> {
    const { onError, ...rest } = options
    return onError === undefined
        ? openSource(source, rest)
        : openOrReport(source, rest, onError)
}

/** `openPdf()` with `onError`: only what the caller's functions throw rejects. */
async function openOrReport(
    source: PdfSource,
    { onPassword, ...options }: OpenPdfOptions,
    onError: OpenPdfErrorOptions['onError'],
): Promise<PdfViewerDocument | undefined> {
    let ended: 'canceled' | 'thrown' | undefined
    async function ask(incorrect: boolean): Promise<string | null> {
        ended = 'thrown'
        const password = await onPassword!(incorrect)
        ended = typeof password === 'string' ? undefined : 'canceled'
        return password
    }
    try {
        return await openSource(source, {
            ...options,
            onPassword: onPassword && ask,
        })
    } catch (error) {
        // The caller stopped it and needs no message.
        if (options.signal?.aborted === true || ended === 'canceled')
            return undefined
        if (ended === 'thrown') throw error
        onError(
            error instanceof PdfPasswordError ||
                error instanceof RentnerPdfError
                ? error
                : new RentnerPdfError(
                      'INTERNAL',
                      errorMessage(error),
                      undefined,
                      { cause: error },
                  ),
        )
        return undefined
    }
}

/**
 * Loads the engine, the worker and the start of the file for a URL of
 * `PdfViewer` before the viewer opens it. The engine takes the longest, and
 * waiting for the file costs a round trip and the time of its server. If the
 * file is XML, `openViewerSource()` stops the engine and the worker.
 */
export function expectPdf(
    source: PdfSource | undefined,
    assetBaseUrl: string | undefined,
    rangeRequests = true,
): void {
    if (typeof source !== 'string' && !(source instanceof URL)) return
    try {
        const { href, pathname } = resolvePdfUrl(source.toString())
        if (pathname.toLowerCase().endsWith('.xml')) return
        const base = resolveAssetBaseUrl(assetBaseUrl)
        startEngine(base)
        expectViewer(href, rangeRequests, base)
    } catch {
        // For example an invalid URL, which opening it reports.
    }
}

/**
 * `openPdf()` for `PdfViewer`: a source whose first bytes are XML comes back
 * as the XML, with no worker or PDF engine loaded.
 */
export async function openViewerSource(
    source: PdfSource,
    options: OpenPdfOptions,
): Promise<PdfViewerDocument | ViewerXmlFile> {
    const opened = await openSource(source, options, isXmlHead)
    return 'xml' in opened
        ? xmlFile(opened.xml, resolveAssetBaseUrl(options.assetBaseUrl))
        : opened
}

/** Runs `task` in a worker of its own, which the signal stops. */
async function inOwnWorker<T>(
    base: string | undefined,
    signal: AbortSignal | undefined,
    task: (client: ViewerClient) => Promise<T>,
): Promise<T> {
    throwIfAborted(signal)
    const client = new ViewerClient(base)
    const unsubscribe =
        signal &&
        subscribeAbort(signal, () =>
            client.interrupt(abortedError(signal.reason)),
        )
    try {
        return await task(client)
    } finally {
        unsubscribe?.()
        client.close()
    }
}

/**
 * XML that the page reads and validates with the viewer's copy of the
 * reader, or else in a worker that loads only the reader. A worker of its
 * own also writes the PDF of the invoice.
 */
function xmlFile(xml: Blob, base: string | undefined): ViewerXmlFile {
    return {
        xml,
        reader: {
            wasm: invoiceWasmUrl(base),
            read: (input, limits, options = {}) =>
                inOwnWorker(base, options.signal, (client) =>
                    client.readInvoice(input, limits, options.validate),
                ),
        },
        write: (layout, { signal } = {}) =>
            inOwnWorker(base, signal, (client) => client.writeLayout(layout)),
    }
}

/** Ends a program that always answers with the same wrong password. */
const MAX_PASSWORDS = 100

function openSource(
    source: PdfSource,
    options: OpenPdfOptions,
): Promise<PdfViewerDocument>
function openSource(
    source: PdfSource,
    options: OpenPdfOptions,
    isXml: (head: Uint8Array) => boolean,
): Promise<PdfViewerDocument | ViewerXmlInput>
async function openSource(
    source: PdfSource,
    {
        assetBaseUrl,
        signal,
        password,
        onPassword,
        onProgress,
        rangeRequests = true,
        cacheBytes = 32 * 1024 * 1024,
    }: OpenPdfOptions,
    isXml?: (head: Uint8Array) => boolean,
): Promise<PdfViewerDocument | ViewerXmlInput> {
    throwIfAborted(signal)
    if (!Number.isSafeInteger(cacheBytes) || cacheBytes < 0)
        throw new RangeError('cacheBytes must be a non-negative safe integer')
    const base = resolveAssetBaseUrl(assetBaseUrl)
    const client = new ViewerClient(base)
    const unsubscribe =
        signal &&
        subscribeAbort(signal, () =>
            client.interrupt(abortedError(signal.reason)),
        )
    try {
        const input = await snapshot(
            source,
            signal,
            (kind) => client.prepare(kind),
            {
                onProgress,
                onRanges: rangeRequests
                    ? (ranges) => {
                          client.ranges = ranges
                      }
                    : undefined,
            },
            isXml,
        )
        if ('xml' in input) {
            // A path that does not name XML has started the engine: stop it.
            client.close()
            stopEngine(base)
            if (typeof source === 'string' || source instanceof URL)
                dropExpectedWorker(resolvePdfUrl(source.toString()).href, base)
            return input
        }
        let supplied = password
        for (let asked = 0; ; asked++) {
            throwIfAborted(signal)
            try {
                // eslint-disable-next-line no-await-in-loop -- Retry only with a password provided by the caller.
                const sizes = await raceAbort(
                    client.open(input, supplied),
                    signal,
                )
                throwIfAborted(signal)
                return createDocument(
                    client,
                    sizes,
                    cacheBytes,
                    invoiceWasmUrl(base),
                )
            } catch (error) {
                throwIfAborted(signal)
                if (
                    !(error instanceof PdfPasswordError) ||
                    !onPassword ||
                    asked === MAX_PASSWORDS
                )
                    throw error
                // eslint-disable-next-line no-await-in-loop -- Keep the immutable file while awaiting the user's next input.
                const next = await raceAbort(
                    Promise.resolve(onPassword(error.incorrect)),
                    signal,
                )
                if (typeof next !== 'string') throw error
                supplied = next
            }
        }
    } catch (error) {
        client.close()
        throw error
    } finally {
        unsubscribe?.()
    }
}
