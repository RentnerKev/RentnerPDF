// Snippet of the highlights and comments of an opened PDF in docs/usage.md.

// #region annotations
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** Marks the lines of the first page that contain a term and says why. */
export async function markTerm(file: File, term: string): Promise<Blob> {
    const pdf = await openPdf(file)
    try {
        const { text } = await pdf.getPageContent(0)
        const lines = text.filter((line) => line.text.includes(term))
        const [first] = lines
        if (!first) return await pdf.getPdfBlob()
        return await pdf.getPdfBlob({
            annotations: [
                { type: 'highlight', pageIndex: 0, boxes: lines },
                {
                    type: 'comment',
                    pageIndex: 0,
                    x: Math.max(0, first.x - 22),
                    y: first.y,
                    text: `Please check "${term}".`,
                },
            ],
        })
    } finally {
        pdf.close()
    }
}
// #endregion annotations
