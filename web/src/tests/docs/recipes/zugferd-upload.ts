// Snippet of docs/recipes/zugferd.md: the XML of an uploaded invoice on a
// server.
// #region upload
import { getInvoiceFile } from '@rentnerkev/pdf'

/** The XML of a Factur-X or ZUGFeRD PDF, or undefined for any other PDF. */
export async function readInvoiceXml(
    upload: Uint8Array,
): Promise<string | undefined> {
    const invoice = await getInvoiceFile(upload)
    return invoice && new TextDecoder().decode(invoice.xml)
}
// #endregion upload
