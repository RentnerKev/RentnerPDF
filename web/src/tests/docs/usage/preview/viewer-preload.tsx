/** @jsxImportSource react */
// Snippet of docs/usage.md: a link that loads the viewer ahead.
// #region viewer-preload
import { preloadPdfViewer } from '@rentnerkev/pdf/viewer'

export function InvoiceLink({ number }: { number: string }) {
    function preload() {
        preloadPdfViewer(`/files/${number}.pdf`)
    }
    return (
        <a
            href={`/invoices/${number}`}
            onPointerEnter={preload}
            onFocus={preload}
        >
            Invoice {number}
        </a>
    )
}
// #endregion viewer-preload
