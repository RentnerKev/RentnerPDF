import type { PdfEncryption } from './encryption.types.ts'
import type { Engine } from './engine.types.ts'

/** A finished PDF for `pdfResponse()`, or its stream from `renderToStream()`. */
export type PdfResponseBody =
    Uint8Array | ArrayBuffer | ReadableStream<Uint8Array>

/** Options of `pdfResponse()` for a finished PDF. */
export interface PdfResponseOptions {
    /**
     * The name the browser shows and saves the PDF under, such as
     * `Invoice RE-1001.pdf`. Any text works: characters that a file name
     * cannot have, such as `/`, `"` and line breaks, become `_`, and a very
     * long name is shortened before its extension.
     */
    readonly filename?: string
    /**
     * Saves the PDF as a file instead of showing it in the browser. Defaults
     * to false.
     */
    readonly download?: boolean
    /** More headers, such as `cache-control`. They win over the own ones. */
    readonly headers?: ConstructorParameters<typeof Headers>[0]
}

/** Options of `pdfResponse()` for a request and its document. */
export interface PdfRequestOptions extends PdfResponseOptions {
    /**
     * The engine to render with, from `createEngine()`. Defaults to the
     * engine `render()` uses, with the options of `configurePdf()` or else
     * the bundled Noto Sans fonts.
     */
    readonly engine?: Engine
    /**
     * Fails the render with `ABORTED` when it has not finished after this
     * many milliseconds.
     */
    readonly timeoutMs?: number
    /**
     * Protects the PDF with a password. A finished PDF cannot get one here:
     * pass `encryption` to the function that renders it, or to `mergePdfs()`.
     */
    readonly encryption?: PdfEncryption | undefined
}
