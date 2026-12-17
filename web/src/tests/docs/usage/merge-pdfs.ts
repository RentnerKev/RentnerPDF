// Snippet of docs/usage.md: several PDFs in one new document.
// #region merge
import { readFile } from 'node:fs/promises'
import { mergePdfs } from '@rentnerkev/pdf'

const [letter, report] = await Promise.all([
    readFile('letter.pdf'),
    readFile('report.pdf'),
])

// The whole letter, then the first three pages of the report.
export const pdf: Uint8Array = await mergePdfs([
    letter,
    { pdf: report, pages: [{ from: 0, to: 2 }] },
])
// #endregion merge
