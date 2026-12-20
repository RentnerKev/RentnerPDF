// Snippet of docs/recipes/zugferd.md: the rules that the XML of a received
// invoice breaks.
// #region validate
import { validateXmlInvoice } from '@rentnerkev/pdf'

/** The errors of an invoice's XML, empty when it is valid. */
export async function invoiceErrors(
    xml: string | Uint8Array,
): Promise<string[]> {
    const validation = await validateXmlInvoice(xml)
    switch (validation.status) {
        case 'valid':
        case 'invalid':
            return validation.findings
                .filter((finding) => finding.severity === 'error')
                .map(
                    ({ rule, line, column, message }) =>
                        `${rule} at ${line}:${column}: ${message}`,
                )
        case 'not-validatable':
        case 'unreadable':
            return [validation.message]
        case 'unsupported':
            return ['The XML is no invoice of EN 16931.']
    }
}
// #endregion validate
