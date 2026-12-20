// Loads with the invoice tab, so pages without it never bundle the reader.
import {
    readXmlInvoiceFrom,
    readXmlInvoiceWith,
} from '../invoice/read-xml-invoice.ts'
import type { XmlInvoiceReading } from '../invoice/Types/xml-invoice.ts'
import type { XmlInvoiceJsonReader } from '../invoice/Types/xml-invoice-reader.ts'
import {
    invoiceWasmReader,
    readWithin,
} from '../invoice/wasm-invoice-reader.ts'
import {
    invoiceReader,
    type InternalViewerDocument,
    type ViewerInvoiceReader,
} from './document.ts'
import type { PdfViewerDocument } from './Types/viewer.ts'

// The copies of the reader that the page cannot instantiate, by URL: after
// a failed download, or under a policy without 'wasm-unsafe-eval'. Their
// documents' workers read instead, as they compile the PDF engine for such
// pages.
const refused = new Set<string>()

async function loadReader(
    { wasm, read }: ViewerInvoiceReader,
    signal: AbortSignal,
): Promise<XmlInvoiceJsonReader> {
    const inWorker: XmlInvoiceJsonReader = (xml, limits) =>
        read(xml, limits, { signal })
    if (refused.has(wasm.href)) return inWorker
    try {
        const onPage = await invoiceWasmReader(wasm)
        return (xml, limits) => readWithin(onPage, xml, limits)
    } catch {
        // The worker reports its own failure if it cannot read either.
        refused.add(wasm.href)
        return inWorker
    }
}

/**
 * Reads the invoice XML of a document of the viewer with the viewer's copy
 * of the reader: on the page, or in the document's worker where the page
 * cannot instantiate it. A document that `openPdf()` did not open reads with
 * the package's reader. An aborted `signal` rejects.
 */
export async function readDocumentInvoice(
    document: PdfViewerDocument,
    xml: Uint8Array,
    signal: AbortSignal,
): Promise<XmlInvoiceReading> {
    const reader = (document as InternalViewerDocument)[invoiceReader]
    if (!reader) return readXmlInvoiceFrom(undefined, xml, {}, signal)
    return readXmlInvoiceWith(() => loadReader(reader, signal), xml, {}, signal)
}
