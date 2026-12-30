import type { XmlInvoiceReadLimits } from '../../invoice/Types/xml-invoice-reader.types.ts'
import type {
    invoiceReader,
    layoutWriter,
    paintPageView,
    prepareWriter,
    renderPageView,
    retireDocument,
} from '../internal-document.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
    ViewerFileRequest,
    ViewerLayoutInput,
} from './protocol.types.ts'
import type {
    PdfInitialView,
    PdfInvoiceFile,
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
    PdfViewerDocument,
    RenderPageOptions,
} from './viewer.types.ts'

export interface InternalRenderOptions extends RenderPageOptions {
    readonly kind?: PdfPageKind
}

export interface RenderPageView {
    (
        index: number,
        options?: RenderPageOptions & { readonly kind?: 'transparent' },
    ): Promise<PdfPageFrame>
    /** The document closes the bitmap, so draw it before the next task. */
    (
        index: number,
        options: InternalRenderOptions,
    ): Promise<PdfPageFrame | PdfPageBitmap>
}

/**
 * The page reads and validates invoice XML with the viewer's copy of the
 * reader. A page that cannot instantiate it lets the document's worker do
 * so instead.
 */
export interface ViewerInvoiceReader {
    /** The viewer's copy of `rentnerpdf_invoice.wasm`. */
    readonly wasm: URL
    /**
     * The JSON of the reading in the worker, in turn with its other work;
     * with `validate`, that of the validation.
     */
    readonly read: (
        xml: Uint8Array | string,
        limits: XmlInvoiceReadLimits,
        options?: {
            readonly signal?: AbortSignal
            readonly validate?: boolean
        },
    ) => Promise<string>
}

/**
 * The PDF of a layout from a worker that loads the PDF writer and the fonts
 * for it alone, so the page never loads the PDF engine.
 */
export type ViewerLayoutWriter = (
    layout: ViewerLayoutInput,
    options?: { readonly signal?: AbortSignal },
) => Promise<Blob>

/** What the invoice tab reads: a document, or the XML of a source. */
export type ViewerInvoiceDocument = Pick<
    PdfViewerDocument,
    'getInvoiceFile'
> & {
    readonly [invoiceReader]?: ViewerInvoiceReader
    /** Only an XML source offers its invoice as a PDF. */
    readonly [layoutWriter]?: ViewerLayoutWriter
}

/** The XML that a source of the viewer holds instead of a PDF. */
export interface ViewerXmlFile {
    readonly xml: Blob
    readonly reader: ViewerInvoiceReader
    readonly write: ViewerLayoutWriter
}

export type InternalViewerDocument = PdfViewerDocument & {
    readonly [renderPageView]?: RenderPageView
    readonly [paintPageView]?: (
        surface: object,
        index: number,
        options: RenderPageOptions,
    ) => Promise<boolean>
    readonly [retireDocument]?: () => void
    readonly [prepareWriter]?: () => void
    readonly [invoiceReader]?: ViewerInvoiceReader
}

/** The worker of a document, or what stands in for it. */
export interface PageRenderer {
    render(
        index: number,
        scale: number,
        kind?: PdfPageKind,
    ): Promise<PdfPageFrame | PdfPageBitmap>
    content(index: number): Promise<PdfPageContent>
    readonly encrypted: boolean
    readonly initialView?: PdfInitialView | undefined
    /** How many milliseconds the worker took for the last page. */
    readonly pageTime: number
    outline(): Promise<readonly PdfOutlineItem[]>
    invoice(): Promise<PdfInvoiceFile | undefined>
    readInvoice(
        xml: Uint8Array | string,
        limits: XmlInvoiceReadLimits,
        validate?: boolean,
    ): Promise<string>
    file(request: ViewerFileRequest): Promise<Blob>
    prepareWriter(): void
    interrupt(): void
    close(): void
}

/** Keeps pages or what they contain, as `createCache()` returns it. */
export type Cache<T> = readonly [
    read: (key: string, readOnly?: boolean) => T | undefined,
    store: (key: string, value: T, bytes: number) => boolean,
    clear: () => void,
]

/** A source that holds XML instead of a PDF. */
export interface ViewerXmlInput {
    readonly xml: Blob
}
