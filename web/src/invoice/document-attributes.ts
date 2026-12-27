import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { validatedInvoiceToCii } from './cii.ts'
import { checkGeneratedXml } from './generated-xml-validation.ts'
import { invoiceError } from './issues.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type { Invoice, InvoiceProfile } from './Types/invoice.types.ts'
import type { PreparedInvoiceDocument } from './Types/presentation.types.ts'
import { isInvoiceProfile } from './validation.ts'

const facturXName = 'factur-x.xml'
const xRechnungName = 'xrechnung.xml'

/** Resolves the locale once for the invoice components under this document. */
function localeOf(lang: string | undefined): string {
    if (lang === undefined) return 'en'
    try {
        return new Intl.Locale(lang).toString()
    } catch (error) {
        if (!(error instanceof RangeError)) throw error
        // The metadata retains the original language for PDF validation.
        return 'en'
    }
}

/**
 * Resolves automatic electronic invoice metadata and its child context
 * together, after the basic rules of the invoice and the full validation
 * of its XML (see `checkGeneratedXml`). PDF/A needs a creation date, which is
 * the issue date of the invoice unless the document has its own.
 */
export function invoiceDocumentAttributes(
    invoice: Invoice,
    attributes: DocumentAttributes,
    profile: InvoiceProfile,
    check: InvoiceXmlCheck,
): PreparedInvoiceDocument {
    const { standard, facturX, attachments, lang } = attributes
    if (!isInvoiceProfile(profile)) {
        throw invoiceError(
            'RPDF-EINVOICE',
            'eInvoice.profile',
            'Expected EN 16931 or XRECHNUNG',
        )
    }
    const standards = typeof standard === 'string' ? [standard] : standard
    const selected = standards?.[0]
    if (
        standards !== undefined &&
        standards.length > 0 &&
        (standards.length !== 1 ||
            (selected !== 'pdf-a-3b' && selected !== 'pdf-a-3u'))
    ) {
        throw invoiceError(
            'RPDF-EINVOICE',
            'standard',
            'eInvoice requires PDF/A-3b or PDF/A-3u',
        )
    }
    if (facturX !== undefined) {
        throw invoiceError(
            'RPDF-EINVOICE',
            'facturX',
            'eInvoice generates the Factur-X metadata',
        )
    }
    const conflict = attachments?.findIndex(({ name }) => {
        const normalized = name.toLowerCase()
        return normalized === facturXName || normalized === xRechnungName
    })
    if (conflict !== undefined && conflict >= 0) {
        throw invoiceError(
            'RPDF-EINVOICE',
            `attachments[${conflict}].name`,
            'eInvoice generates the invoice XML attachment',
        )
    }

    const xRechnung = profile === 'XRECHNUNG'
    const name = xRechnung ? xRechnungName : facturXName
    const presentation = { invoice, locale: localeOf(lang) }
    const src = validatedInvoiceToCii(invoice, profile)
    // Last, so that nothing fails while the validation runs.
    const validation = checkGeneratedXml(
        { invoice, profile, syntax: 'cii', xml: src },
        check,
    )
    return {
        attributes: {
            ...attributes,
            creationDate:
                attributes.creationDate ?? `${invoice.issueDate}T00:00:00Z`,
            standard: selected ?? 'pdf-a-3b',
            facturX: { conformanceLevel: profile, documentFileName: name },
            attachments: [
                ...(attachments ?? []),
                {
                    name,
                    src,
                    mimeType: 'text/xml',
                    description: xRechnung
                        ? 'XRechnung invoice'
                        : 'Factur-X invoice',
                    relationship: 'Alternative',
                },
            ],
        },
        presentation,
        validation,
    }
}
