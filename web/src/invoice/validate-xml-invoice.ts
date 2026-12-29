import type {
    XmlInvoiceReadOptions,
    XmlInvoiceSource,
} from './Types/xml-invoice.types.ts'
import type { XmlInvoiceValidation } from './Types/xml-invoice-validation.types.ts'
import { readWithin } from './wasm-invoice-reader.ts'
import { runXmlInvoice, wasmUrlOf } from './xml-invoice-engine.ts'
import { xmlInvoiceEngine } from './xml-invoice-reader.ts'

/**
 * Validates the XML of an electronic invoice that someone
 * sent you: EN 16931 in CII or UBL 2.1, such as Factur-X and ZUGFeRD 2.x of
 * the profiles BASIC, EN 16931 and EXTENDED, and XRechnung. It checks the
 * structure of the schema, the rules of the syntax binding, the business
 * rules of EN 16931 with their code lists and, for XRechnung of any
 * version, the rules of XRechnung 3.0.2, as the KoSIT Validator 1.6.3
 * checks them with the XRechnung configuration 3.0.2. Each finding names
 * its rule, the business terms and the position in the XML.
 *
 * MINIMUM and BASIC WL do not conform to EN 16931: their result is
 * `not-validatable`. `unchecked` lists what the validation left out, such
 * as the rules of EXTENDED beyond EN 16931. The result is a technical check
 * of the XML, not a legal or tax assessment of the invoice.
 *
 * `validateInvoice()` checks an `Invoice` object before RentnerPDF writes
 * its XML; this function checks XML as it is, from any producer. It reads
 * with the same Rust engine and limits as `readXmlInvoice()`.
 */
export async function validateXmlInvoice(
    xml: XmlInvoiceSource,
    options: XmlInvoiceReadOptions = {},
): Promise<XmlInvoiceValidation> {
    return (await runXmlInvoice(
        async () => {
            const { validate } = await xmlInvoiceEngine(wasmUrlOf(options))
            return (input, limits) => readWithin(validate, input, limits)
        },
        xml,
        options,
    )) as XmlInvoiceValidation
}
