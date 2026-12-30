import type { Engine } from '../../engine/Types/engine.types.ts'
import type { XmlInvoiceReadOptions } from './xml-invoice.types.ts'

/** Options of `renderXmlInvoice()`. */
export interface XmlInvoiceRenderOptions extends XmlInvoiceReadOptions {
    /**
     * The name of the XML file, which the first page names as the original
     * invoice together with the SHA-256 hash of its bytes.
     */
    readonly fileName: string
    /** The language of the labels, numbers and dates. Defaults to `'en'`. */
    readonly locale?: 'en' | 'de'
    /**
     * The engine that renders the PDF, such as one with your fonts, or with
     * `assetBaseUrl` in a browser. Defaults to the engine of `render()`,
     * which needs the fonts of `configurePdf()` in Cloudflare Workers.
     */
    readonly engine?: Pick<Engine, 'render'>
    /**
     * Cancels the call: it rejects with an `ABORTED` error once the XML is
     * read, and the render stops as `RenderOptions.signal` describes.
     */
    readonly signal?: AbortSignal
}
