import { createElement, type ReactElement, type ReactNode } from 'react'
import { markReactComponent } from '../components/react-component.ts'
import { forwardUnknown } from '../components/unknown-properties.ts'
import { assertInvoice } from '../invoice/document.ts'
import { invoicePages } from '../invoice/invoice-document.ts'
import type {
    InvoiceDocumentParts,
    InvoiceDocumentProps,
} from '../invoice/Types/invoice-document.types.ts'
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

const parts: Readonly<Record<keyof InvoiceDocumentParts<ReactNode>, unknown>> =
    {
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
export const InvoiceDocument = /*#__PURE__*/ markReactComponent(
    (props: InvoiceDocumentProps<ReactNode>): ReactElement => {
        assertInvoice(props.invoice, 'invoice')
        return invoicePages<ReactNode>(
            { ...props, ...forwardUnknown('InvoiceDocument', props) },
            (name, attributes, ...children) =>
                createElement(
                    parts[name] as (props: object) => ReactNode,
                    attributes,
                    ...children,
                ),
        ) as ReactElement
    },
    'InvoiceDocument',
)
