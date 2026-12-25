// What the parts of the viewer ask of a document beyond its public API.
// Symbols keep it out of the way of applications.
import type {
    ViewerInvoiceDocument,
    ViewerXmlFile,
} from './Types/document.types.ts'

export const renderPageView = Symbol('rentnerpdf.renderPageView')

/** Paints a page on a canvas of the viewer; `false` without a context. */
export const paintPageView = Symbol('rentnerpdf.paintPageView')

/** Closes a document that a newer one replaces, after its exports. */
export const retireDocument = Symbol('rentnerpdf.retireDocument')

/** Loads what saves annotations, once there are some. */
export const prepareWriter = Symbol('rentnerpdf.prepareWriter')

/** How the invoice tab reads the XML of the document. */
export const invoiceReader = Symbol('rentnerpdf.invoiceReader')

/** How the invoice of an XML source becomes a PDF. */
export const layoutWriter = Symbol('rentnerpdf.layoutWriter')

/** The XML of a source for the invoice tab, saved under `name`. */
export function xmlInvoiceDocument(
    { xml, reader, write }: ViewerXmlFile,
    name: string,
): ViewerInvoiceDocument {
    return {
        getInvoiceFile: async () => ({ name, xml }),
        [invoiceReader]: reader,
        [layoutWriter]: write,
    }
}
