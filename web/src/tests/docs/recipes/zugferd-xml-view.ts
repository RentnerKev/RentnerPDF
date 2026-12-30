// Snippet of docs/recipes/zugferd.md: a PDF view of invoice XML.
// #region view
import { readFile, writeFile } from 'node:fs/promises'
import { openInvoice } from '@rentnerkev/pdf'

const received = await openInvoice(await readFile('xrechnung.xml'), {
    fileName: 'xrechnung.xml',
})
if (!received.invoice) throw new Error(received.message)

// The PDF is for reading and printing; xrechnung.xml stays the invoice.
export const pdf = await received.toPdf({ locale: 'de' })
await writeFile('xrechnung.pdf', pdf)
// #endregion view
