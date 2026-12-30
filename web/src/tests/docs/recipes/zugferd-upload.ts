// Snippet of docs/recipes/zugferd.md: what an uploaded invoice says and whether
// it is valid.
// #region upload
import { openInvoice } from '@rentnerkev/pdf'

/** What the page shows about an uploaded PDF or XML file. */
export async function readUpload(file: File) {
    const received = await openInvoice(file)
    if (!received.invoice) return { message: received.message }

    const { number, seller, totals, currency } = received.invoice
    const { valid, errors } = await received.validate()
    return {
        number, // 'RE-2026-0042'
        seller: seller.name, // 'Muster IT GmbH'
        amount: `${totals.payableAmount} ${currency}`, // '838.95 EUR'
        valid,
        errors: errors.map(({ rule, message }) => `${rule}: ${message}`),
    }
}
// #endregion upload
