// Snippet of docs/recipes/zugferd.md: the functions behind openInvoice().
// #region steps
import { getInvoiceFile, validateXmlInvoice } from '@rentnerkev/pdf'

/** The validation of the XML in a PDF, or undefined for any other PDF. */
export async function validatePdfInvoice(pdf: Uint8Array) {
    const file = await getInvoiceFile(pdf)
    return file && (await validateXmlInvoice(file.xml))
}
// #endregion steps
