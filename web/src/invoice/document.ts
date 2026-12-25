import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { invoiceDocument } from './document-symbol.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type {
    EInvoiceOptions,
    InvoicePresentation,
    PreparedInvoiceDocument,
} from './Types/presentation.types.ts'
import { invoiceError } from './validation.ts'

/**
 * The attributes and invoice context of a document with `eInvoice`, whose
 * XML the output validates as `check` says.
 */
export function prepareInvoiceDocument(
    attributes: DocumentAttributes,
    options: EInvoiceOptions,
    { sync, validate, signal }: InvoiceXmlCheck,
): PreparedInvoiceDocument {
    const invoice = options?.invoice
    if (typeof invoice?.[invoiceDocument] !== 'function') {
        throw invoiceError(
            'INVOICE_INPUT',
            'eInvoice.invoice',
            'Expected an invoice from createInvoice()',
        )
    }
    return invoice[invoiceDocument](
        attributes,
        options.profile,
        sync,
        validate,
        signal,
    )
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
