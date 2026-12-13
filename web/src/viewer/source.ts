import { subscribeAbort, throwIfAborted } from '../engine/abort.ts'
import { encodeDocument } from '../engine/encode.ts'
import { RentnerPdfError, toRentnerPdfError } from '../engine/errors.ts'
import { prepareInput } from '../engine/prepare.ts'
import type { ViewerInput } from './Types/protocol.ts'
import type { PdfSource } from './Types/viewer.ts'

const inputLimit = 128 * 1024 * 1024

function checkLimit(bytes: number): void {
    if (bytes > inputLimit)
        throw new RentnerPdfError(
            'LIMIT_EXCEEDED',
            'PDF exceeds the viewer input limit of 128 MiB',
        )
}

function checkSize(bytes: number): void {
    if (bytes === 0) throw new RentnerPdfError('INVALID_DOCUMENT', 'empty PDF')
    checkLimit(bytes)
}

function blobPart(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
    return bytes.buffer instanceof ArrayBuffer
        ? (bytes as Uint8Array<ArrayBuffer>)
        : new Uint8Array(bytes)
}

function resolvePdfUrl(source: string): URL {
    if (source.trim() === '')
        throw new RentnerPdfError('INVALID_DOCUMENT', 'PDF URL is empty')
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
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            'PDF source must be a valid URL',
            undefined,
            { cause },
        )
    }
    if (
        url.protocol !== 'https:' &&
        url.protocol !== 'http:' &&
        url.protocol !== 'blob:'
    )
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            'PDF URL must use HTTP, HTTPS, or the blob protocol',
        )
    if (url.username !== '' || url.password !== '')
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            'PDF URLs may not contain credentials',
        )
    return url
}

function cancelDownload(stream: Pick<ReadableStream, 'cancel'>): void {
    // The failure belongs to the source response, not its canceled stream.
    void stream.cancel().catch(() => undefined)
}

async function readPdf(
    response: Response,
    signal: AbortSignal | undefined,
): Promise<Blob> {
    const body = response.body
    let finished = false
    try {
        throwIfAborted(signal)
        if (!response.ok)
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                `PDF download failed (HTTP ${response.status})`,
            )
        checkLimit(Number(response.headers.get('content-length')))
        if (body === null)
            throw new RentnerPdfError('INVALID_DOCUMENT', 'empty PDF')

        const reader = body.getReader()
        const unsubscribe =
            signal && subscribeAbort(signal, () => cancelDownload(reader))
        try {
            let size = 0
            const chunks: Uint8Array<ArrayBuffer>[] = []
            while (true) {
                // oxlint-disable-next-line no-await-in-loop -- A stream must be read sequentially so the limit can stop the next read.
                const result = await reader.read()
                throwIfAborted(signal)
                if (result.done) break
                size += result.value.byteLength
                checkLimit(size)
                chunks.push(blobPart(result.value))
            }
            finished = true
            checkSize(size)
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
    prepare?: () => void,
): Promise<Blob> {
    const url = resolvePdfUrl(source)
    prepare?.()
    try {
        const response = await fetch(url.href, { signal })
        return await readPdf(response, signal)
    } catch (error) {
        throwIfAborted(signal)
        if (error instanceof RentnerPdfError) throw error
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            'Could not download the PDF',
            undefined,
            { cause: error },
        )
    }
}

export async function snapshot(
    source: PdfSource,
    signal?: AbortSignal,
    prepare?: () => void,
): Promise<ViewerInput> {
    throwIfAborted(signal)
    if (typeof source === 'string')
        return { pdf: await downloadPdf(source, signal, prepare) }
    if ('href' in source)
        return { pdf: await downloadPdf(source.href, signal, prepare) }
    if ('size' in source) {
        checkSize(source.size)
        return { pdf: source }
    }
    if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
        checkSize(source.byteLength)
        // Snapshot the view without detaching the caller's bytes. Workers can
        // clone the same immutable Blob when they restart.
        const bytes = source instanceof Uint8Array ? blobPart(source) : source
        return { pdf: new Blob([bytes]) }
    }
    const { document, locate } = await prepareInput(source.document, signal)
    throwIfAborted(signal)
    try {
        // Request privately owned asset views, also for subsequent restarts.
        return { layout: encodeDocument(document, []) }
    } catch (error) {
        throw toRentnerPdfError(error, locate)
    }
}
