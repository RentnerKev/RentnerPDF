import type {
    EngineOptions,
    FontSource,
    RenderInput,
} from '../../engine/Types/engine.types.ts'
import type { RentnerPdfError } from '../../engine/errors.ts'
import type { PageSelection } from '../../engine/Types/page-export.types.ts'
import type { InitialView } from '../../ir/ir.generated.ts'
import type { PdfPasswordError } from '../client-worker.ts'

/**
 * A PDF as bytes, a Blob (including a File), or an HTTP(S) or
 * blob URL. Relative URL strings resolve against the browser document.
 * The viewer accepts up to 128 MiB of PDF data. Pass `{ document }` to preview
 * a RentnerPDF document directly from layout, with the font options of the
 * engine that exports it.
 */
export type PdfSource =
    | Uint8Array
    | ArrayBuffer
    | Blob
    | string
    | URL
    | PdfDocumentSource

/** A RentnerPDF document that the viewer lays out itself. */
export interface PdfDocumentSource extends Readonly<
    Pick<EngineOptions, 'fonts' | 'defaultFont' | 'fontFallback'>
> {
    readonly document: RenderInput
}

/** Bytes received so far. The total is absent for an unknown-length response. */
export interface PdfViewerProgress {
    readonly loaded: number
    readonly total?: number
}

/**
 * How a document asks to be opened, like `initialView` of `<Document>`:
 * `page` is counted from 1. The print dialog is left out.
 */
export type PdfInitialView = Readonly<Omit<InitialView, 'print'>>

export interface PdfOutlineItem {
    readonly title: string
    readonly page?: number
    readonly left?: number
    readonly top?: number
    readonly children: readonly PdfOutlineItem[]
}

/** The XML of an electronic invoice inside a PDF. */
export interface PdfInvoiceFile {
    /** Its name in the PDF, for example `factur-x.xml`. */
    readonly name: string
    /**
     * Its bytes as the PDF has them, not checked. Empty if the PDF is
     * damaged there and they cannot be decoded.
     */
    readonly xml: Blob
}

/**
 * Values keyed by fully qualified AcroForm name. Buttons use their PDF export
 * value, or an empty string when off. A list with `multiple` has one value per
 * line.
 */
export type PdfFormValues = Readonly<Record<string, string>>

export interface PdfFormField extends PdfPageBox {
    readonly name: string
    readonly label?: string
    readonly type: 'text' | 'checkbox' | 'radio' | 'select'
    /** Empty for a `password`, also if the PDF contains one. */
    readonly value: string
    readonly readOnly?: boolean
    readonly required?: boolean
    readonly multiline?: boolean
    readonly password?: boolean
    readonly maxLength?: number
    readonly exportValue?: string
    readonly editable?: boolean
    readonly list?: boolean
    /** Whether several `options` can be selected. */
    readonly multiple?: boolean
    readonly noToggleToOff?: boolean
    readonly options?: readonly {
        readonly label: string
        readonly value: string
    }[]
}

/**
 * Another PDF to write into the same file: its bytes or a Blob for all of its
 * pages, or an object with one of them and a selection of pages.
 */
export type PdfMergeSource =
    | Uint8Array
    | ArrayBuffer
    | Blob
    | {
          readonly pdf: Uint8Array | ArrayBuffer | Blob
          /** The pages to take in their order; all of them by default. */
          readonly pages?: readonly PageSelection[]
      }

/** Text that the exported PDF marks in yellow. */
export interface PdfHighlight {
    readonly type: 'highlight'
    /** The page in the open document, counted from 0. */
    readonly pageIndex: number
    /** The marked areas of the page, usually one per line. */
    readonly boxes: readonly PdfTextBox[]
    /** The marked text, for a list of the marks. The file has only the areas. */
    readonly text?: string
}

/** A note that the exported PDF shows as an icon on the page. */
export interface PdfComment {
    readonly type: 'comment'
    /** The page in the open document, counted from 0. */
    readonly pageIndex: number
    /** The left edge of the icon, which is 20 points wide and high. */
    readonly x: number
    /** The top edge of the icon. */
    readonly y: number
    /** Plain text. It can have several lines. */
    readonly text: string
}

/** Placed in unscaled points from the top left of the page, like its content. */
export type PdfAnnotation = PdfHighlight | PdfComment

export interface PdfFileOptions {
    readonly signal?: AbortSignal
    /** Export edited AcroForm values. Omit to receive the original bytes. */
    readonly formValues?: PdfFormValues
    /**
     * Whole font files for form text that neither the fonts in the PDF nor
     * the packaged Noto Sans can show, such as Arabic or Devanagari.
     */
    readonly formFonts?: readonly FontSource[]
    /** Highlights and comments to add to the pages of this document. */
    readonly annotations?: readonly PdfAnnotation[]
    /**
     * Export only these pages, in this order and turned as requested. Takes
     * the selection of `exportPages()`. Omit to receive the whole document.
     */
    readonly pages?: readonly PageSelection[]
    /**
     * Other PDFs to write before the pages of this one, joined as by
     * `mergePdfs()`. `error.path` of a PDF that cannot be merged counts this
     * document in its place, such as `sources[2]`.
     */
    readonly before?: readonly PdfMergeSource[]
    /** Other PDFs to write after the pages of this one. */
    readonly after?: readonly PdfMergeSource[]
}

export interface OpenPdfOptions {
    /** Open an encrypted PDF locally with the supplied password. */
    readonly password?: string
    /**
     * Request a password, or ask for another after an incorrect attempt, up
     * to 100 times. `null` gives up. A PDF that only has an owner password
     * opens without it.
     */
    readonly onPassword?: (
        incorrect: boolean,
    ) => string | null | Promise<string | null>
    readonly onProgress?: (progress: PdfViewerProgress) => void
    /** Allow incremental requests for large HTTP documents. Defaults to true. */
    readonly rangeRequests?: boolean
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

/** Why a PDF did not open. */
export type PdfOpenError = PdfPasswordError | RentnerPdfError

/** `openPdf()` with a function for its errors, so it needs no `try`. */
export interface OpenPdfErrorOptions extends OpenPdfOptions {
    /**
     * Gets the reason if the PDF does not open: `error.code` is
     * `'PASSWORD_REQUIRED'`, `'INCORRECT_PASSWORD'` or a code of
     * `RentnerPdfError`. `openPdf()` then returns `undefined`. It also does
     * so, without a call, after your own `signal` or a `null` from
     * `onPassword`.
     */
    readonly onError: (error: PdfOpenError) => void
}

/** The options of the viewer that decide what it loads first. */
export interface PreloadPdfViewerOptions extends Pick<
    OpenPdfOptions,
    'assetBaseUrl' | 'rangeRequests'
> {
    /**
     * Drops the PDF that waits for a viewer, for example because the user has
     * signed out. It has no effect on a viewer that has taken the PDF over.
     */
    readonly signal?: AbortSignal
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

/** An area that can be turned, like a line of text. */
export interface PdfTextBox extends PdfPageBox {
    /** Clockwise degrees about the top left of the area. */
    readonly angle?: number
}

export interface PdfTextRun extends PdfTextBox {
    readonly text: string
}

/** What a note, a highlight or another mark in the PDF says. */
export interface PdfPageComment extends PdfPageBox {
    readonly text: string
}

export type PdfPageLink = PdfPageBox &
    (
        | { readonly href: string }
        | {
              readonly page: number
              readonly left?: number
              readonly top?: number
          }
    )

/** Selectable text in reading order and links with zero-based page destinations. */
export interface PdfPageContent {
    readonly text: readonly PdfTextRun[]
    readonly links: readonly PdfPageLink[]
    readonly fields: readonly PdfFormField[]
    /** Comments in the PDF; left out on a page without any. */
    readonly comments?: readonly PdfPageComment[]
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
    readonly isEncrypted: boolean
    /** How the document asks to be opened, or undefined if it does not say. */
    readonly initialView?: PdfInitialView | undefined
    /** Read bookmarks on demand. Page indices are zero-based. */
    getOutline(options?: PdfPageOptions): Promise<readonly PdfOutlineItem[]>
    /**
     * The embedded XML of a Factur-X or ZUGFeRD invoice, or undefined
     * without one. The file is not checked.
     */
    getInvoiceFile(
        options?: PdfPageOptions,
    ): Promise<PdfInvoiceFile | undefined>
    /** Page indices start at zero. */
    getPageSize(index: number): PdfPageSize
    /** Extract text and link regions independently of the raster scale. */
    getPageContent(
        index: number,
        options?: PdfPageOptions,
    ): Promise<PdfPageContent>
    /** The original file, or a PDF generated on demand from the open layout. */
    getPdfBlob(options?: PdfFileOptions): Promise<Blob>
    /** Render a zero-based page. An aborted request rejects with code ABORTED. */
    renderPage(
        index: number,
        options?: RenderPageOptions,
    ): Promise<PdfPageFrame>
    /** Stops the worker, aborts pending requests and releases the cache. Idempotent. */
    close(): void
}
