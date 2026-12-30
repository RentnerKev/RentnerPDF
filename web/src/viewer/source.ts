import { raceAbort, subscribeAbort, throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { concatBytes } from '../engine/bytes.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type { ViewerInput } from './Types/protocol.types.ts'
import type { OpenPdfOptions, PdfSource } from './Types/viewer.types.ts'
import { headSize, maxPdfBytes } from './limits.ts'
import { firstRange, takeResponse } from './preload.ts'
import { contentRange, PdfRanges, version } from './ranges.ts'
import { xmlHeadLength } from '../engine/xml-head.ts'
import type { ViewerXmlInput } from './Types/document.types.ts'

interface SourceOptions {
    readonly onProgress?: OpenPdfOptions['onProgress']
    readonly onRanges?: (ranges: PdfRanges) => void
}

/** Tells XML from a PDF by the first bytes of a file. */
type XmlTest = (head: Uint8Array) => boolean

/** The file as XML or as a PDF, by its first bytes. */
async function typed(
    file: Blob,
    isXml: XmlTest | undefined,
): Promise<ViewerInput | ViewerXmlInput> {
    return isXml?.(
        new Uint8Array(await file.slice(0, xmlHeadLength).arrayBuffer()),
    )
        ? { xml: file }
        : { pdf: file }
}

function invalid(message: string, cause?: unknown) {
    return new RentnerPdfError(
        'INVALID_DOCUMENT',
        message,
        undefined,
        cause !== undefined ? { cause } : undefined,
    )
}

function checkLimit(bytes: number): void {
    if (bytes > maxPdfBytes)
        throw new RentnerPdfError(
            'LIMIT_EXCEEDED',
            'PDF exceeds the viewer input limit of 128 MiB',
        )
}

function checkSize(bytes: number): void {
    if (bytes === 0) throw invalid('empty PDF')
    checkLimit(bytes)
}

export function resolvePdfUrl(source: string): URL {
    if (source.trim() === '') throw invalid('PDF URL is empty')
    const browser = globalThis as {
        readonly document?: { readonly baseURI: string }
        readonly location?: { readonly href: string }
    }
    let url: URL
    try {
        url = new URL(
            source,
            browser.document?.baseURI ?? browser.location?.href,
        )
    } catch (cause) {
        throw invalid('PDF source must be a valid URL', cause)
    }
    if (
        url.protocol !== 'https:' &&
        url.protocol !== 'http:' &&
        url.protocol !== 'blob:'
    )
        throw invalid('PDF URL must use HTTP, HTTPS, or the blob protocol')
    if (url.username !== '' || url.password !== '')
        throw invalid('PDF URLs may not contain credentials')
    return url
}

function cancelDownload(stream: Pick<ReadableStream, 'cancel'>): void {
    // The failure belongs to the source response, not its canceled stream.
    void stream.cancel().catch(() => undefined)
}

async function readPdf(
    response: Response,
    signal: AbortSignal | undefined,
    expected?: number,
    progress?: OpenPdfOptions['onProgress'],
    onHead?: (head: Uint8Array) => void,
): Promise<Uint8Array<ArrayBuffer>[]> {
    const body = response.body
    let finished = false
    try {
        throwIfAborted(signal)
        if (!response.ok)
            throw invalid(`PDF download failed (HTTP ${response.status})`)
        const declared = Number(response.headers.get('content-length'))
        checkLimit(declared)
        const total =
            !response.headers.get('content-encoding') && declared > 0
                ? declared
                : undefined
        if (body === null) throw invalid('empty PDF')

        const reader = body.getReader()
        const unsubscribe =
            signal && subscribeAbort(signal, () => cancelDownload(reader))
        try {
            let size = 0
            const chunks: Uint8Array<ArrayBuffer>[] = []
            while (true) {
                // eslint-disable-next-line no-await-in-loop -- A stream must be read sequentially so the limit can stop the next read.
                const result = await reader.read()
                throwIfAborted(signal)
                if (result.done) break
                size += result.value.byteLength
                checkLimit(size)
                if (expected !== undefined && size > expected)
                    throw invalid('PDF range exceeds its declared length')
                chunks.push(arrayBufferBytes(result.value))
                if (onHead && size >= xmlHeadLength) {
                    onHead(concatBytes(chunks))
                    onHead = undefined
                }
                progress?.(
                    total && size <= total
                        ? { loaded: size, total }
                        : { loaded: size },
                )
            }
            finished = true
            checkSize(size)
            onHead?.(concatBytes(chunks))
            if (expected !== undefined && size !== expected)
                throw invalid('Incomplete PDF range')
            if (total !== size) progress?.({ loaded: size, total: size })
            return chunks
        } finally {
            unsubscribe?.()
            reader.releaseLock()
        }
    } finally {
        if (!finished && body !== null) cancelDownload(body)
    }
}

async function downloadPdf(
    source: string,
    signal: AbortSignal | undefined,
    prepare: ((kind: 'pdf' | 'layout') => void) | undefined,
    { onProgress, onRanges }: SourceOptions,
    isXml: XmlTest | undefined,
): Promise<ViewerInput | ViewerXmlInput> {
    const url = resolvePdfUrl(source)
    // The engine starts while the file downloads: at once for a PDF or a
    // path that names one, or else once the first bytes show a PDF. The
    // first bytes decide what the file is either way.
    const early = !isXml || url.pathname.toLowerCase().endsWith('.pdf')
    if (early) prepare?.('pdf')
    const useRanges = !!onRanges && url.protocol !== 'blob:'
    function request() {
        return useRanges
            ? fetch(url.href, { signal, ...firstRange }).catch(
                  (error: unknown) => {
                      throwIfAborted(signal)
                      if (error instanceof TypeError)
                          return fetch(url.href, { signal })
                      throw error
                  },
              )
            : fetch(url.href, { signal })
    }
    async function read(
        first: Response,
    ): Promise<ViewerInput | ViewerXmlInput> {
        let response = first
        let xml = false
        const recognize =
            isXml &&
            ((head: Uint8Array) => {
                xml = isXml(head)
                if (!xml && !early) prepare?.('pdf')
            })
        if (useRanges && (response.status === 206 || response.status === 416)) {
            const range = contentRange(response)
            if (range && range.total > maxPdfBytes) {
                if (response.body) cancelDownload(response.body)
                checkLimit(range.total)
            }
            const validator = version(response)
            if (
                range?.start === 0 &&
                range.end === Math.min(headSize, range.total) &&
                (validator || range.end === range.total)
            ) {
                const ranges =
                    validator && range.end < range.total
                        ? new PdfRanges(
                              url.href,
                              range.total,
                              validator,
                              readPdf,
                              (loaded, total) =>
                                  onProgress?.({ loaded, total }),
                          )
                        : undefined
                try {
                    const head = await readPdf(
                        response,
                        signal,
                        range.end,
                        undefined,
                        (start) => {
                            recognize?.(start)
                            if (!xml) ranges?.prepare()
                        },
                    )
                    if (!ranges) {
                        onProgress?.({ loaded: range.end, total: range.end })
                        const bytes = arrayBufferBytes(concatBytes(head))
                        const file = new Blob([bytes])
                        return xml ? { xml: file } : { pdf: file, bytes }
                    }
                    if (!xml) {
                        const pdf = await ranges.start(head, signal)
                        if (!ranges.complete) onRanges(ranges)
                        return pdf
                    }
                } catch (error) {
                    ranges?.close()
                    throw error
                }
                // XML has no parts to load on demand: read all of it.
            } else if (response.body) cancelDownload(response.body)
            // Missing range metadata or a strong ETag requires a single response.
            response = await fetch(url.href, { signal })
        }
        if (response.status === 206) {
            if (response.body) cancelDownload(response.body)
            throw invalid('Unexpected partial PDF response')
        }
        const file = new Blob(
            await readPdf(response, signal, undefined, onProgress, recognize),
        )
        return xml ? { xml: file } : { pdf: file }
    }
    try {
        const preloaded = await takeResponse(url.href, useRanges, signal)
        if (preloaded)
            try {
                return await read(preloaded)
            } catch (error) {
                // The connection can break while the response waits. Only the
                // request of the viewer itself reports that.
                if (error instanceof RentnerPdfError) throw error
            }
        throwIfAborted(signal)
        return await read(await request())
    } catch (error) {
        throwIfAborted(signal)
        if (error instanceof RentnerPdfError) throw error
        throw invalid('Could not download the PDF', error)
    }
}

/**
 * The input of a source for the worker. With `isXml`, a source whose first
 * bytes are XML comes back as such, and a URL whose path does not end in
 * `.pdf` starts the engine (`prepare`) only once its first bytes show a PDF.
 */
export async function snapshot(
    source: PdfSource,
    signal?: AbortSignal,
    prepare?: (kind: 'pdf' | 'layout') => void,
    options: SourceOptions = {},
    isXml?: XmlTest,
): Promise<ViewerInput | ViewerXmlInput> {
    throwIfAborted(signal)
    if (typeof source === 'string' || 'href' in source)
        return downloadPdf(
            typeof source === 'string' ? source : source.href,
            signal,
            prepare,
            options,
            isXml,
        )
    if ('size' in source) {
        checkSize(source.size)
        const input = await typed(source, isXml)
        throwIfAborted(signal)
        options.onProgress?.({ loaded: source.size, total: source.size })
        return input
    }
    if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
        checkSize(source.byteLength)
        // Snapshot the view without detaching the caller's bytes. Workers can
        // clone the same immutable Blob when they restart.
        const bytes =
            source instanceof Uint8Array ? arrayBufferBytes(source) : source
        const pdf = new Blob([bytes])
        options.onProgress?.({ loaded: pdf.size, total: pdf.size })
        return typed(pdf, isXml)
    }
    prepare?.('layout')
    // Most viewers show PDFs, which need none of the code for elements.
    const { layoutInput } = await raceAbort(
        import('./layout-source.ts'),
        signal,
    )
    return { layout: await layoutInput(source, signal) }
}
