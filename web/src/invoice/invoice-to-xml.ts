import { validatedInvoiceToCii } from './cii.ts'
import type { Invoice, InvoiceXmlOptions } from './Types/invoice.ts'
import { invoiceToUbl } from './ubl.ts'
import { assertValidInvoice, invoiceError } from './validation.ts'

/** @experimental */
export function invoiceToXml(
    invoice: Invoice,
    options: InvoiceXmlOptions,
): string {
    switch (options?.format) {
        case 'factur-x':
            return validatedInvoiceToCii(invoice, 'EN 16931')
        case 'xrechnung-cii':
            return validatedInvoiceToCii(invoice, 'XRECHNUNG')
        case 'xrechnung-ubl':
            assertValidInvoice(invoice, 'XRECHNUNG')
            return invoiceToUbl(invoice)
        default:
            throw invoiceError(
                'INVOICE_INPUT',
                'format',
                'Expected factur-x, xrechnung-cii, or xrechnung-ubl.',
            )
    }
}
