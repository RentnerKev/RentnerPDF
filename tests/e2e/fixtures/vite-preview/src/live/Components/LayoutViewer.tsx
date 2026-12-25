import PdfViewer from '@rentnerkev/pdf/viewer'
import { useMemo } from 'react'
import { liveInvoice, type LiveDraft } from '../documents.ts'

const style = { width: 760, height: 700 }

/** The PDF viewer with the document itself as its source. */
export default function LayoutViewer({ draft }: { readonly draft: LiveDraft }) {
    const source = useMemo(() => ({ document: liveInvoice(draft) }), [draft])
    return (
        <PdfViewer
            title="PDF preview"
            source={source}
            initialScale={1}
            style={style}
        />
    )
}
