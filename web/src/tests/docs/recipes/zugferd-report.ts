// Snippet of docs/recipes/zugferd.md: the validation report of a received
// invoice, a PDF or an XML file, stored beside it.
// #region report
import { writeFile } from 'node:fs/promises'
import {
    createXmlInvoiceReport,
    getInvoiceFile,
    validateXmlInvoice,
    type InvoiceFile,
    type XmlInvoiceReport,
} from '@rentnerkev/pdf'

/** The invoice XML of an upload: the file in a PDF, or the upload itself. */
async function invoiceOf(upload: File): Promise<InvoiceFile | undefined> {
    const bytes = new Uint8Array(await upload.arrayBuffer())
    const head = new TextDecoder().decode(bytes.subarray(0, 1024))
    if (!head.includes('%PDF-')) return { name: upload.name, xml: bytes }
    return await getInvoiceFile(bytes)
}

/** Validates an uploaded PDF or XML invoice and stores the report as JSON. */
export async function storeInvoiceReport(
    upload: File,
    path: string,
): Promise<XmlInvoiceReport | undefined> {
    const invoice = await invoiceOf(upload)
    if (invoice === undefined) return undefined
    const validation = await validateXmlInvoice(invoice.xml)
    const report = await createXmlInvoiceReport(validation, invoice.xml, {
        fileName: invoice.name,
    })
    await writeFile(path, `${JSON.stringify(report, null, 2)}\n`)
    return report
}
// #endregion report
