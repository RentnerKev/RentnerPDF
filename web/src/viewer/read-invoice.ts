// Loads with the invoice tab, so pages without it never bundle the reader.
import {
    readXmlInvoiceFrom,
    readXmlInvoiceWith,
} from '../invoice/read-xml-invoice.ts'
import type { XmlInvoiceReading } from '../invoice/Types/xml-invoice.types.ts'
import type {
    XmlInvoiceEngine,
    XmlInvoiceJsonReader,
    XmlInvoiceReadLimits,
} from '../invoice/Types/xml-invoice-reader.types.ts'
import type { XmlInvoiceValidation } from '../invoice/Types/xml-invoice-validation.types.ts'
import {
    invoiceWasmEngine,
    readWithin,
} from '../invoice/wasm-invoice-reader.ts'
import { runXmlInvoice } from '../invoice/xml-invoice-engine.ts'
import { xmlInvoiceEngine } from '../invoice/xml-invoice-reader.ts'
import { invoiceReader } from './internal-document.ts'
import type {
    ViewerInvoiceDocument,
    ViewerInvoiceReader,
} from './Types/document.types.ts'

// The copies of the reader that the page cannot instantiate, by URL: after
// a failed download, or under a policy without 'wasm-unsafe-eval'. Their
// documents' workers read and validate instead, as they compile the PDF
// engine for such pages.
const refused = new Set<string>()

/** What the reader does with the XML: read it, or validate it. */
type InvoiceTask = keyof XmlInvoiceEngine

async function loadReader(
    { wasm, read }: ViewerInvoiceReader,
    signal: AbortSignal,
    task: InvoiceTask = 'read',
): Promise<XmlInvoiceJsonReader> {
    // A reading asks the worker as before; only a validation says so.
    function inWorker(xml: Uint8Array | string, limits: XmlInvoiceReadLimits) {
        return read(
            xml,
            limits,
            task === 'validate' ? { signal, validate: true } : { signal },
        )
    }
    if (refused.has(wasm.href)) return inWorker
    try {
        const onPage = (await invoiceWasmEngine(wasm))[task]
        return (xml, limits) => readWithin(onPage, xml, limits)
    } catch {
        // The worker reports its own failure if it cannot read either.
        refused.add(wasm.href)
        return inWorker
    }
}

/**
 * Reads the invoice XML of a document of the viewer, or of an XML source,
 * with the viewer's copy of the reader: on the page, or in a worker where the
 * page cannot instantiate it. A document that `openPdf()` did not open reads
 * with the package's reader. An aborted `signal` rejects.
 */
export async function readDocumentInvoice(
    document: ViewerInvoiceDocument,
    xml: Uint8Array,
    signal: AbortSignal,
): Promise<XmlInvoiceReading> {
    const reader = document[invoiceReader]
    if (!reader) return readXmlInvoiceFrom(undefined, xml, {}, signal)
    return readXmlInvoiceWith(() => loadReader(reader, signal), xml, {}, signal)
}

/**
 * Validates the invoice XML of a document like `validateXmlInvoice()`, with
 * the same copy of the reader as `readDocumentInvoice()` and in the same
 * place: on the page, or in a worker where the page cannot instantiate it.
 * An aborted `signal` rejects.
 */
export async function validateDocumentInvoice(
    document: ViewerInvoiceDocument,
    xml: Uint8Array,
    signal: AbortSignal,
): Promise<XmlInvoiceValidation> {
    const reader = document[invoiceReader]
    return (await runXmlInvoice(
        reader
            ? () => loadReader(reader, signal, 'validate')
            : async () => {
                  const { validate } = await xmlInvoiceEngine()
                  return (input, limits) => readWithin(validate, input, limits)
              },
        xml,
        {},
        signal,
    )) as XmlInvoiceValidation
}
