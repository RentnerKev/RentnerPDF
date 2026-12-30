import { reportWarnings } from '../engine/markup.ts'
import { optionWarnings } from '../engine/option-names.ts'
import type { Engine } from '../engine/Types/engine.types.ts'
import type { PdfBytes } from '../engine/Types/render-result.types.ts'
import type { InvoicePlatform } from './Types/invoice-platform.types.ts'
import type { ReceivedInvoicePdfOptions } from './Types/open-invoice.types.ts'
import type { XmlInvoice, XmlInvoiceSource } from './Types/xml-invoice.types.ts'
import { xmlInvoiceView } from './xml-invoice-view.ts'

/**
 * `renderXmlInvoice()` for `toPdf()` of an opened invoice, whose XML has been
 * read. It is loaded when somebody needs the PDF, with the components of its
 * page.
 */
export async function receivedInvoicePdf(
    { withEngine }: InvoicePlatform,
    xml: XmlInvoiceSource,
    invoice: XmlInvoice,
    fileName: string,
    options: ReceivedInvoicePdfOptions,
): Promise<PdfBytes> {
    const unknown = optionWarnings('toPdf()', options)
    const { engine, signal } = options
    const document = await xmlInvoiceView(
        xml,
        { ...options, fileName },
        async () => ({ status: 'ready', invoice }),
    )
    function render(renderer: Pick<Engine, 'render'>): Promise<PdfBytes> {
        reportWarnings(renderer, unknown)
        return renderer.render(document, { signal })
    }
    return engine === undefined ? withEngine(render, signal) : render(engine)
}
