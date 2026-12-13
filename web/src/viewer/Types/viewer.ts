import type { RenderInput } from '../../engine/Types/engine.ts'

/** Unencrypted PDF bytes or a RentnerPDF document to preview directly from layout. */
export type PdfSource =
    Uint8Array | ArrayBuffer | { readonly document: RenderInput }

export interface OpenPdfOptions {
    /**
     * Same-origin directory serving the package's dist/wasm/pkg and, for
     * layout previews, dist/fonts. Relative URLs resolve against the page.
     * Defaults to the installed package's dist directory.
     */
    readonly assetBaseUrl?: string | URL
    /** Cancels opening, including layout and loading the worker. */
    readonly signal?: AbortSignal
    /** Maximum stored RGBA bytes per document. Defaults to 32 MiB. Zero disables caching. */
    readonly cacheBytes?: number
}

export interface RenderPageOptions {
    /** Pixels per PDF point. Defaults to 1. */
    readonly scale?: number
    /** Aborts this request, including an in-flight rasterization. */
    readonly signal?: AbortSignal
    /** Visible pages take precedence over speculative work. Defaults to visible. */
    readonly priority?: 'visible' | 'background'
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
    /** Render a zero-based page. An aborted request rejects with code ABORTED. */
    renderPage(
        index: number,
        options?: RenderPageOptions,
    ): Promise<PdfPageFrame>
    /** Stops the worker, aborts pending requests and releases the cache. Idempotent. */
    close(): void
}
