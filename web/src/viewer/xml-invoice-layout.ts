// Loads with the first PDF of an XML source: the page lays out the view and
// the viewer's worker writes it, so the PDF engine never loads on the page.
import { throwIfAborted } from '../engine/abort.ts'
import type { XmlInvoiceRenderOptions } from '../invoice/Types/render-xml-invoice.types.ts'
import type { XmlInvoiceReading } from '../invoice/Types/xml-invoice.types.ts'
import { xmlInvoiceView } from '../invoice/xml-invoice-view.ts'
import type { ViewerLayoutInput } from './Types/protocol.types.ts'
import type { PdfInvoiceFile } from './Types/viewer.types.ts'
import { snapshot } from './source.ts'

/**
 * The layout of the PDF that `renderXmlInvoice()` renders for the XML of a
 * source, from the reading that the viewer shows. The PDF names the file by
 * its `name`, and the worker writes it with the viewer's Noto Sans.
 */
export async function xmlInvoiceLayout(
    { name, xml }: PdfInvoiceFile,
    reading: XmlInvoiceReading,
    options: Pick<XmlInvoiceRenderOptions, 'locale' | 'signal'>,
): Promise<ViewerLayoutInput> {
    const { signal } = options
    const bytes = new Uint8Array(await xml.arrayBuffer())
    throwIfAborted(signal)
    const view = await xmlInvoiceView(
        bytes,
        { ...options, fileName: name },
        async () => reading,
    )
    const input = await snapshot({ document: view }, signal)
    if (!('layout' in input)) throw new Error('Expected a layout')
    return input.layout
}
