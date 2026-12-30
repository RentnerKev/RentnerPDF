import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { invoiceDocument } from './document-symbol.ts'
import { invoiceError } from './issues.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type { Invoice } from './Types/invoice.types.ts'
import type {
    EInvoiceOptions,
    InvoicePresentation,
    PreparedInvoiceDocument,
} from './Types/presentation.types.ts'

/** Whether `value` comes from `createInvoice()`. */
function isInvoice(value: unknown): value is Invoice {
    return typeof (value as Invoice | null)?.[invoiceDocument] === 'function'
}

export function assertInvoice(
    value: unknown,
    path: string,
): asserts value is Invoice {
    if (!isInvoice(value)) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            'Expected an invoice from createInvoice()',
        )
    }
}

/**
 * The attributes and invoice context of a document with `eInvoice`, whose
 * XML the output validates as `check` says.
 */
export function prepareInvoiceDocument(
    attributes: DocumentAttributes,
    eInvoice: EInvoiceOptions | Invoice,
    { sync, validate, signal }: InvoiceXmlCheck,
): PreparedInvoiceDocument {
    const options: Partial<EInvoiceOptions> | null = isInvoice(eInvoice)
        ? { invoice: eInvoice }
        : eInvoice
    const invoice = options?.invoice
    assertInvoice(invoice, 'eInvoice.invoice')
    return invoice[invoiceDocument](
        attributes,
        options?.profile ?? 'EN 16931',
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
