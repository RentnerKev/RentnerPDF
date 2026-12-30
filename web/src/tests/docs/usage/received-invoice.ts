// Snippet of docs/usage.md: a received invoice from the upload to the PDF.
// #region open
import { openInvoice } from '@rentnerkev/pdf'

export async function readInvoice(file: File) {
    const received = await openInvoice(file) // a PDF or XML
    if (!received.invoice) return { message: received.message }

    const { valid, errors } = await received.validate()
    return {
        number: received.invoice.number, // 'RE-2026-0042'
        total: received.invoice.totals.payableAmount, // '838.95'
        valid,
        errors,
        report: await received.toReport(), // JSON to store or send
        pdf: await received.toPdf({ locale: 'de' }), // to read and print
    }
}
// #endregion open
