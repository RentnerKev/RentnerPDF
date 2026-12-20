// Snippet of docs/recipes/zugferd.md: a PDF view of an invoice that arrives
// as XML only.
// #region view
import { readFile, writeFile } from 'node:fs/promises'
import { renderXmlInvoice } from '@rentnerkev/pdf'

const xml = await readFile('xrechnung.xml')
export const pdf = await renderXmlInvoice(xml, {
    fileName: 'xrechnung.xml',
    locale: 'de',
})
// The PDF is for reading and printing; xrechnung.xml stays the invoice.
await writeFile('xrechnung.pdf', pdf)
// #endregion view
