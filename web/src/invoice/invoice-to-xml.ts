import { invoiceToCii } from './cii.ts'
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
            assertValidInvoice(invoice, 'EN 16931')
            return invoiceToCii(invoice, 'EN 16931')
        case 'xrechnung-cii':
            assertValidInvoice(invoice, 'XRECHNUNG')
            return invoiceToCii(invoice, 'XRECHNUNG')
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
