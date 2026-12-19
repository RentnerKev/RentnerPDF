import { subscribeAbort, throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { encodeDocument } from '../engine/encode.ts'
import { RentnerPdfError, toRentnerPdfError } from '../engine/errors.ts'
import { fontList } from '../engine/fonts.ts'
import { prepareInput } from '../engine/prepare.ts'
import type { DocumentInput } from '../ir/Types/input.ts'
import type { ViewerInput } from './Types/protocol.ts'
import type {
    OpenPdfOptions,
    PdfInvoiceFile,
    PdfSource,
} from './Types/viewer.ts'
import { maxPdfBytes } from './limits.ts'
import { blockSize, contentRange, PdfRanges, version } from './ranges.ts'

interface SourceOptions {
    readonly onProgress?: OpenPdfOptions['onProgress']
    readonly onRanges?: (ranges: PdfRanges) => void
}

const invalid = (message: string, cause?: unknown) =>
    new RentnerPdfError(
        'INVALID_DOCUMENT',
        message,
        undefined,
        cause !== undefined ? { cause } : undefined,
    )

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

function resolvePdfUrl(source: string): URL {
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
): Promise<Blob> {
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
                progress?.(
                    total && size <= total
                        ? { loaded: size, total }
                        : { loaded: size },
                )
            }
            finished = true
            checkSize(size)
            if (expected !== undefined && size !== expected)
                throw invalid('Incomplete PDF range')
            if (total !== size) progress?.({ loaded: size, total: size })
            return new Blob(chunks)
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
): Promise<Blob> {
    const url = resolvePdfUrl(source)
    prepare?.('pdf')
    try {
        const useRanges = onRanges && url.protocol !== 'blob:'
        let response = await (useRanges
            ? fetch(url.href, {
                  signal,
                  headers: { Range: `bytes=0-${blockSize - 1}` },
              }).catch((error: unknown) => {
                  throwIfAborted(signal)
                  if (error instanceof TypeError)
                      return fetch(url.href, { signal })
                  throw error
              })
            : fetch(url.href, { signal }))
        if (useRanges && (response.status === 206 || response.status === 416)) {
            const range = contentRange(response)
            if (range && range.total > maxPdfBytes) {
                if (response.body) cancelDownload(response.body)
                checkLimit(range.total)
            }
            const validator = version(response)
            if (
                range?.start === 0 &&
                range.end === Math.min(blockSize, range.total) &&
                (validator || range.end === range.total)
            ) {
                const head = await readPdf(response, signal, range.end)
                if (!validator || range.end === range.total) {
                    onProgress?.({ loaded: head.size, total: head.size })
                    return head
                }
                const ranges = new PdfRanges(
                    url.href,
                    head,
                    range.total,
                    validator,
                    readPdf,
                    (loaded, total) => onProgress?.({ loaded, total }),
                )
                const first = await ranges.start(signal)
                if (!ranges.complete) onRanges(ranges)
                return first
            }
            // Missing range metadata or a strong ETag requires a single response.
            if (response.body) cancelDownload(response.body)
            response = await fetch(url.href, { signal })
        }
        if (response.status === 206) {
            if (response.body) cancelDownload(response.body)
            throw invalid('Unexpected partial PDF response')
        }
        return await readPdf(response, signal, undefined, onProgress)
    } catch (error) {
        throwIfAborted(signal)
        if (error instanceof RentnerPdfError) throw error
        throw invalid('Could not download the PDF', error)
    }
}

/** The invoice that the PDF of a layout would contain. */
function invoiceOf({
    facturX,
    attachments,
}: DocumentInput): PdfInvoiceFile | undefined {
    const name = facturX?.documentFileName ?? 'factur-x.xml'
    const src = facturX && attachments?.find((file) => file.name === name)?.src
    return src === undefined
        ? undefined
        : {
              name,
              xml: new Blob(
                  [src instanceof Uint8Array ? arrayBufferBytes(src) : src],
                  { type: 'text/xml' },
              ),
          }
}

export async function snapshot(
    source: PdfSource,
    signal?: AbortSignal,
    prepare?: (kind: 'pdf' | 'layout') => void,
    options: SourceOptions = {},
): Promise<ViewerInput> {
    throwIfAborted(signal)
    if (typeof source === 'string' || 'href' in source)
        return {
            pdf: await downloadPdf(
                typeof source === 'string' ? source : source.href,
                signal,
                prepare,
                options,
            ),
        }
    if ('size' in source) {
        checkSize(source.size)
        options.onProgress?.({ loaded: source.size, total: source.size })
        return { pdf: source }
    }
    if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
        checkSize(source.byteLength)
        // Snapshot the view without detaching the caller's bytes. Workers can
        // clone the same immutable Blob when they restart.
        const bytes =
            source instanceof Uint8Array ? arrayBufferBytes(source) : source
        const pdf = new Blob([bytes])
        options.onProgress?.({ loaded: pdf.size, total: pdf.size })
        return { pdf }
    }
    prepare?.('layout')
    const fonts = fontList(source.fonts)
    const { document, locate } = await prepareInput(source.document, signal)
    throwIfAborted(signal)
    try {
        // Snapshot immutable Blobs once so open, worker restart, and PDF export
        // pass zero-copy Blob handles without cloning asset bytes per message.
        const encoded = encodeDocument(document)
        return {
            layout: {
                ir: new Blob([arrayBufferBytes(encoded.ir)]),
                assets: encoded.assets.map(
                    (asset) => new Blob([arrayBufferBytes(asset)]),
                ),
                fonts: fonts.map((font) => new Blob([arrayBufferBytes(font)])),
                hasDefaultFonts: source.defaultFont !== false,
                fontFallback: structuredClone(source.fontFallback ?? []),
                invoice: invoiceOf(document),
            },
        }
    } catch (error) {
        throw toRentnerPdfError(error, locate)
    }
}
