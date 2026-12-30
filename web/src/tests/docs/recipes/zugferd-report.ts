// Snippet of docs/recipes/zugferd.md: the validation report of a received
// invoice, a PDF or an XML file, stored beside it.
// #region report
import { writeFile } from 'node:fs/promises'
import { openInvoice, type XmlInvoiceReport } from '@rentnerkev/pdf'

/** Validates an uploaded PDF or XML invoice and stores the report as JSON. */
export async function storeInvoiceReport(
    upload: File,
    path: string,
): Promise<XmlInvoiceReport | undefined> {
    const received = await openInvoice(upload)
    if (!received.invoice) return undefined
    const report = await received.toReport()
    await writeFile(path, `${JSON.stringify(report, null, 2)}\n`)
    return report
}
// #endregion report
