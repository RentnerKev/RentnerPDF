// Snippets of docs/usage.md: pages of an existing PDF in a new one.
// #region export
import { readFile } from 'node:fs/promises'
import { exportPages } from '@rentnerkev/pdf'

const report = await readFile('report.pdf')

// Page indices count from 0: the fourth page turned to the right, then the
// first three pages.
export const pdf: Uint8Array = await exportPages(report, {
    pages: [
        { pageIndex: 3, rotate: 90 },
        { from: 0, to: 2 },
    ],
})
// #endregion export

// #region errors
import { RentnerPdfError } from '@rentnerkev/pdf'

export let problem = ''
try {
    await exportPages(report, { pages: [0, 12] })
} catch (error) {
    // 'INVALID_PAGE_SELECTION at pages[1]'
    if (error instanceof RentnerPdfError)
        problem = `${error.code} at ${error.path}`
}
// #endregion errors
