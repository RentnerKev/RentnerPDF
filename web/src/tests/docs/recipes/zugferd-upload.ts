// Snippet of docs/recipes/zugferd.md: what an uploaded invoice says and whether
// it is valid.
// #region upload
import { openInvoice } from '@rentnerkev/pdf'

/** What the page shows about an uploaded PDF or XML file. */
export async function readUpload(form: FormData) {
    const file = form.get('invoice')
    if (!(file instanceof File)) return { message: 'Choose a file' }
    const received = await openInvoice(file)
    if (!received.invoice) return { message: received.message }

    const { number, seller, totals, currency } = received.invoice
    const { valid, errors, message } = await received.validate()
    return {
        number, // 'RE-2026-0042'
        seller: seller.name, // 'Muster IT GmbH'
        amount: totals.payableAmount, // '838.95'
        currency, // 'EUR'
        valid,
        errors: errors.map((error) => `${error.rule}: ${error.message}`),
        message, // why the rules do not apply, for example to MINIMUM
    }
}
// #endregion upload
