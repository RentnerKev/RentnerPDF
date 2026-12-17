// Snippet of the page export of an opened PDF in docs/usage.md.

// #region export
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** The first page of a PDF, then its third one turned to the right. */
export async function exportSelection(file: File): Promise<Blob> {
    const pdf = await openPdf(file)
    try {
        return await pdf.getPdfBlob({
            pages: [0, { pageIndex: 2, rotate: 90 }],
        })
    } finally {
        pdf.close()
    }
}
// #endregion export
