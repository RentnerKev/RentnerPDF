/** @jsxImportSource react */
// Snippet of docs/usage.md: fonts for text in form fields.

// #region viewer-forms
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'

export function ApplicationForm({
    source,
    arabic,
}: {
    source: PdfSource
    arabic: Uint8Array
}) {
    return (
        <PdfViewer
            source={source}
            formFonts={[arabic]}
            className="h-full w-full"
        />
    )
}
// #endregion viewer-forms
