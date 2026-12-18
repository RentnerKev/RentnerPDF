// Snippet of the invoice data of an opened PDF in docs/usage.md.

// #region invoice
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** The XML of an electronic invoice, or undefined for any other PDF. */
export async function readInvoiceXml(file: File): Promise<string | undefined> {
    const pdf = await openPdf(file)
    try {
        const invoice = await pdf.getInvoiceFile()
        return await invoice?.xml.text()
    } finally {
        pdf.close()
    }
}
// #endregion invoice
