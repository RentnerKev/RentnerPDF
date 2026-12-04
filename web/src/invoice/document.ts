import type { DocumentAttributes } from '../components/Types/props.ts'
import { invoiceDocument } from './document-symbol.ts'
import type {
    EInvoiceOptions,
    InvoicePresentation,
    PreparedInvoiceDocument,
} from './Types/presentation.ts'
import { invoiceError } from './validation.ts'

export function prepareInvoiceDocument(
    attributes: DocumentAttributes,
    options: EInvoiceOptions,
): PreparedInvoiceDocument {
    const invoice = options?.invoice
    if (typeof invoice?.[invoiceDocument] !== 'function') {
        throw invoiceError(
            'INVOICE_INPUT',
            'eInvoice.invoice',
            'Expected an invoice from createInvoice()',
        )
    }
    return invoice[invoiceDocument](attributes, options.profile)
}

/** Resolves a component's invoice or reports the missing document context. */
export function requireInvoice(
    presentation: InvoicePresentation | undefined,
    component: string,
): InvoicePresentation {
    if (presentation === undefined) {
        throw invoiceError(
            'RPDF-EINVOICE',
            'eInvoice',
            `<${component}> requires a <Document> with eInvoice`,
        )
    }
    return presentation
}
