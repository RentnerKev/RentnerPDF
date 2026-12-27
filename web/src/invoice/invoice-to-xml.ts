import { validatedInvoiceToCii } from './cii.ts'
import { checkGeneratedXml } from './generated-xml-validation.ts'
import { invoiceError } from './issues.ts'
import type { GeneratedInvoiceXml } from './Types/generated-xml.types.ts'
import type {
    Invoice,
    InvoiceProfile,
    InvoiceXmlOptions,
} from './Types/invoice.types.ts'
import { invoiceToUbl } from './ubl.ts'
import { assertValidInvoice } from './validation.ts'

/** The XML of `format` after the basic rules of the input. */
function writtenXml(
    invoice: Invoice,
    format: InvoiceXmlOptions['format'],
): GeneratedInvoiceXml {
    function cii(profile: InvoiceProfile): GeneratedInvoiceXml {
        return {
            invoice,
            profile,
            syntax: 'cii',
            xml: validatedInvoiceToCii(invoice, profile),
        }
    }
    switch (format) {
        case 'factur-x':
            return cii('EN 16931')
        case 'xrechnung-cii':
            return cii('XRECHNUNG')
        case 'xrechnung-ubl':
            assertValidInvoice(invoice, 'XRECHNUNG')
            return {
                invoice,
                profile: 'XRECHNUNG',
                syntax: 'ubl',
                xml: invoiceToUbl(invoice),
            }
        default:
            throw invoiceError(
                'INVOICE_INPUT',
                'format',
                'Expected factur-x, xrechnung-cii, or xrechnung-ubl.',
            )
    }
}

/**
 * @experimental Writes the XML of an invoice in `format`. It checks the
 * basic rules of `validateInvoice()` on the invoice and then the XML with
 * the full rules of EN 16931 and XRechnung, as `validateXmlInvoice()` does;
 * a broken rule throws `INVOICE_INVALID`. In a browser, the full rules
 * apply once `loadInvoiceValidation()` has resolved; until then only the
 * basic rules do.
 */
export function invoiceToXml(
    invoice: Invoice,
    options: InvoiceXmlOptions,
): string {
    const generated = writtenXml(invoice, options?.format)
    checkGeneratedXml(generated, { sync: true })
    return generated.xml
}
