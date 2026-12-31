import { assertInvoice } from '../invoice/document.ts'
import { invoicePages } from '../invoice/invoice-document.ts'
import type {
    InvoiceDocumentParts,
    InvoiceDocumentProps,
} from '../invoice/Types/invoice-document.types.ts'
import { jsx } from '../jsx-runtime.ts'
import type {
    Component,
    PdfElement,
    PdfNode,
} from '../jsx/Types/element.types.ts'
import {
    Document,
    Footer,
    Page,
    PageNumber,
    QrCode,
    Table,
    Text,
    TotalPages,
    View,
} from './components.ts'
import { forwardUnknown } from './unknown-properties.ts'

const parts: Readonly<Record<keyof InvoiceDocumentParts<PdfNode>, unknown>> = {
    Document,
    Page,
    Footer,
    View,
    Text,
    QrCode,
    Table,
    PageNumber,
    TotalPages,
}

/**
 * A complete invoice as a PDF with its XML: `<InvoiceDocument
 * invoice={invoice} letterhead={file('letterhead.pdf')} />`. It has the
 * address for the window of an envelope (DIN 5008), the title, dates,
 * references, lines, totals, payment terms with a QR code and notes. For a
 * layout of your own, use a `Document` with `eInvoice` and the other invoice
 * components. @experimental
 */
export function InvoiceDocument(
    props: InvoiceDocumentProps<PdfNode>,
): PdfElement {
    assertInvoice(props.invoice, 'invoice')
    return invoicePages<PdfNode>(
        { ...props, ...forwardUnknown('InvoiceDocument', props) },
        (name, attributes, ...children) =>
            jsx(
                parts[name] as Component<object>,
                children.length === 0
                    ? attributes
                    : { ...attributes, children },
            ),
    ) as PdfElement
}

/**
 * `<InvoiceDocument>` for code without JSX: `render(invoiceDocument({
 * invoice }))`. @experimental
 */
export function invoiceDocument(
    props: InvoiceDocumentProps<PdfNode>,
): PdfElement {
    return jsx(InvoiceDocument, props)
}
