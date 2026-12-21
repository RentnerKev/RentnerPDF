// Snippet of docs/recipes/zugferd.md: the validation report of a received
// invoice, stored beside it.
// #region report
import { writeFile } from 'node:fs/promises'
import {
    createXmlInvoiceReport,
    getInvoiceFile,
    validateXmlInvoice,
    type XmlInvoiceReport,
} from '@rentnerkev/pdf'

/** Validates the XML of an uploaded PDF and stores the report as JSON. */
export async function storeInvoiceReport(
    upload: Uint8Array,
    path: string,
): Promise<XmlInvoiceReport | undefined> {
    const invoice = await getInvoiceFile(upload)
    if (invoice === undefined) return undefined
    const validation = await validateXmlInvoice(invoice.xml)
    const report = await createXmlInvoiceReport(validation, invoice.xml, {
        fileName: invoice.name,
    })
    await writeFile(path, `${JSON.stringify(report, null, 2)}\n`)
    return report
}
// #endregion report
