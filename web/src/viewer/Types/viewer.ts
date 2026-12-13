import type { RenderInput } from '../../engine/Types/engine.ts'

/**
 * An unencrypted PDF as bytes, a Blob (including a File), or an HTTP(S) or
 * blob URL. Relative URL strings resolve against the browser document.
 * The viewer accepts up to 128 MiB of PDF data. Pass `{ document }` to preview
 * a RentnerPDF document directly from layout.
 */
export type PdfSource =
    | Uint8Array
    | ArrayBuffer
    | Blob
    | string
    | URL
    | { readonly document: RenderInput }

export interface OpenPdfOptions {
    /**
     * Optional same-origin override for the packaged worker, WASM and fonts.
     * Without this option, module-aware bundlers resolve the files automatically.
     * Relative overrides resolve against the page and contain wasm/pkg and fonts.
     */
    readonly assetBaseUrl?: string | URL
    /** Cancels opening, including layout and loading the worker. */
    readonly signal?: AbortSignal
    /** Maximum stored RGBA bytes per document. Defaults to 32 MiB. Zero disables caching. */
    readonly cacheBytes?: number
}

export interface PdfPageOptions {
    /** Aborts this request, including an in-flight rasterization. */
    readonly signal?: AbortSignal
    /** Visible pages take precedence over speculative work. Defaults to visible. */
    readonly priority?: 'visible' | 'background'
}

export interface RenderPageOptions extends PdfPageOptions {
    /** Pixels per PDF point. Defaults to 1. */
    readonly scale?: number
}

/** Unscaled PDF points relative to the top left of the displayed page. */
export interface PdfPageBox {
    readonly x: number
    readonly y: number
    readonly width: number
    readonly height: number
}

export interface PdfTextRun extends PdfPageBox {
    readonly text: string
    /** Clockwise degrees about the top left of this run. */
    readonly angle?: number
}

export type PdfPageLink = PdfPageBox &
    (
        | { readonly href: string }
        | { readonly page: number; readonly top?: number }
    )

/** Selectable text in reading order and links with zero-based page destinations. */
export interface PdfPageContent {
    readonly text: readonly PdfTextRun[]
    readonly links: readonly PdfPageLink[]
}

/** Display dimensions in PDF points, with page rotation already applied. */
export interface PdfPageSize {
    readonly width: number
    readonly height: number
}

/** Pixel dimensions and tightly packed RGBA8 rows for new ImageData(rgba, width, height). */
export interface PdfPageFrame {
    readonly width: number
    readonly height: number
    /** Owned by the caller. Mutating or transferring the pixels is safe. */
    readonly rgba: Uint8ClampedArray<ArrayBuffer>
}

export interface PdfViewerDocument {
    readonly pageCount: number
    /** Page indices start at zero. */
    getPageSize(index: number): PdfPageSize
    /** Extract text and link regions independently of the raster scale. */
    getPageContent(
        index: number,
        options?: PdfPageOptions,
    ): Promise<PdfPageContent>
    /** The original file, or a PDF generated on demand from the open layout. */
    getPdfBlob(options?: { readonly signal?: AbortSignal }): Promise<Blob>
    /** Render a zero-based page. An aborted request rejects with code ABORTED. */
    renderPage(
        index: number,
        options?: RenderPageOptions,
    ): Promise<PdfPageFrame>
    /** Stops the worker, aborts pending requests and releases the cache. Idempotent. */
    close(): void
}
