import type { FontFallbackRule } from '../../engine/Types/engine.types.ts'
import type { PageSelection } from '../../engine/Types/page-export.types.ts'
import type { XmlInvoiceReadLimits } from '../../invoice/Types/xml-invoice-reader.types.ts'
import type { WorkerError } from '../../worker/Types/protocol.types.ts'
import type {
    PdfInitialView,
    PdfInvoiceFile,
    PdfPageContent,
    PdfPageFrame,
    PdfOutlineItem,
    PdfFormValues,
} from './viewer.types.ts'

export interface ViewerLayoutInput {
    readonly ir: Blob
    readonly assets: readonly Blob[]
    readonly fonts: readonly Blob[]
    readonly hasDefaultFonts: boolean
    readonly fontFallback: readonly FontFallbackRule[]
    /** Stays on the page, which does not need the engine for it. */
    readonly invoice?: PdfInvoiceFile
}

/**
 * How the viewer wants a page other than as opaque pixels: without the white
 * paper, so that it can lie on another page, or as a `PdfPageBitmap` where
 * that is faster. Never both, because a bitmap rounds transparent colors.
 */
export type PdfPageKind = 'transparent' | 'bitmap'

/**
 * An opaque page as an `ImageBitmap`, which a canvas shows without another
 * copy of the pixels. The cache of the document closes it.
 */
export interface PdfPageBitmap {
    readonly width: number
    readonly height: number
    readonly bitmap: { close(): void }
}

export interface ViewerPdf {
    readonly pdf: Blob
    /**
     * The same file for the worker that opens it first. Reading a Blob takes
     * a trip to another process of the browser.
     */
    readonly bytes?: Uint8Array<ArrayBuffer>
}

export type ViewerInput = ViewerPdf | { layout: ViewerLayoutInput }

/** A PDF to write next to the open document. */
export interface ViewerMergeFile {
    readonly pdf: Blob
    readonly pages?: readonly PageSelection[]
}

/** The pages of the open document to write, and the PDFs around them. */
export interface ViewerFileParts {
    readonly pages?: readonly PageSelection[]
    readonly before?: readonly ViewerMergeFile[]
    readonly after?: readonly ViewerMergeFile[]
}

/** What differs from the file of the open document. */
export interface ViewerFileRequest {
    readonly values?: PdfFormValues
    /** Fonts for values that the document and Noto Sans cannot show. */
    readonly fonts?: readonly Blob[]
    /** What `encodeAnnotations` returns. */
    readonly annotations?: Blob
    /** Without them, the file has exactly the pages of the document. */
    readonly parts?: ViewerFileParts
}

// Each worker owns a single document and processes one request at a time.
export type ViewerRequest =
    | { type: 'prepare'; layout?: boolean; writer?: boolean }
    | {
          type: 'open'
          source: ViewerInput
          cachedModule?: object
          /**
           * Reply with the module the worker compiles, for the page to keep.
           * Firefox cannot pass one to a page that may not compile
           * WebAssembly: the reply would fail with `messageerror` (#392).
           */
          returnModule?: boolean
          password?: string
          /** The file is encrypted, as an earlier attempt has shown. */
          isEncrypted?: boolean
          /** The module that decrypts the file, if the page has it. */
          security?: object
          partial?: boolean
          /** The page knows how the file asks to be opened, or goes without. */
          skipsView?: boolean
      }
    | { type: 'outline' }
    | { type: 'invoice' }
    /**
     * Invoice XML that the page cannot read because it cannot instantiate
     * the invoice reader, for example under a Content Security Policy
     * without 'wasm-unsafe-eval'.
     */
    | {
          type: 'readInvoice'
          xml: Uint8Array | string
          limits: XmlInvoiceReadLimits
          /** Validate the XML with the same module instead of reading it. */
          validate?: boolean
      }
    /**
     * `pdf` is the complete file of the open document. `writer` is the
     * module that writes changes, if the page has it.
     */
    | ({ type: 'fill'; pdf: Blob; writer?: object } & ViewerFileRequest & {
              values: PdfFormValues
          })
    | {
          type: 'render'
          index: number
          scale: number
          kind?: PdfPageKind
      }
    | { type: 'content'; index: number }
    | {
          type: 'export'
          source: ViewerInput
          annotations?: Blob
          parts?: ViewerFileParts
          writer?: object
      }
    /**
     * The PDF of a layout without an open document, such as the view of
     * invoice XML that a source holds instead of a PDF.
     */
    | { type: 'writeLayout'; layout: ViewerLayoutInput }

export type ViewerResponse =
    | {
          type: 'opened'
          encrypted: boolean
          sizes: Float64Array<ArrayBuffer>
          /** Without `skipsView`. */
          initialView?: PdfInitialView
          cachedModule?: object
          /** The module that decrypted the file, for the page to keep. */
          security?: object
      }
    | { type: 'locked'; cachedModule?: object }
    | {
          type: 'missing'
          id: number
          /** Only how the file asks to be opened needs the object. */
          isOptional?: boolean
          cachedModule?: object
      }
    | { type: 'outline'; items: readonly PdfOutlineItem[] }
    | { type: 'invoice'; file?: PdfInvoiceFile }
    /** The JSON of the `XmlInvoiceReading`, or of the `XmlInvoiceValidation`. */
    | { type: 'invoiceReading'; json: string }
    | { type: 'rendered'; frame: PdfPageFrame | PdfPageBitmap }
    | { type: 'content'; content: PdfPageContent }
    | { type: 'exported'; pdf: Blob }
    | { type: 'failed'; error: WorkerError }

/** Only the dedicated worker surface used by the viewer, independent of lib.dom. */
export interface ViewerWorker {
    addEventListener(
        type: 'message',
        handle: (event: { data: ViewerResponse }) => void,
        options: { once: true },
    ): void
    addEventListener(
        type: 'error' | 'messageerror',
        handle: (event: { message?: string; preventDefault(): void }) => void,
    ): void
    postMessage(request: ViewerRequest, transfer: ArrayBuffer[]): void
    terminate(): void
}
