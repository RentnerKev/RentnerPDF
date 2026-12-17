// Snippet of the page export and merging of an opened PDF in docs/usage.md.

// #region export
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** The first page of a PDF, its third one turned to the right, then the terms. */
export async function exportSelection(file: File, terms: Blob): Promise<Blob> {
    const pdf = await openPdf(file)
    try {
        return await pdf.getPdfBlob({
            pages: [0, { pageIndex: 2, rotate: 90 }],
            after: [terms],
        })
    } finally {
        pdf.close()
    }
}
// #endregion export
