import { PdfPreview } from '@rentnerkev/pdf/react'
import PdfViewer from '@rentnerkev/pdf/viewer'
import { renderComparison, useComparison } from '../Hooks/useComparison.ts'

const style = { width: 760, height: 700 }

/** The preview of a document and its exported PDF. */
export default function Comparison({ name }: { readonly name: string }) {
    const comparison = useComparison(name)
    if (comparison === undefined) return <p>Rendering…</p>
    return (
        <main style={{ display: 'flex' }}>
            <PdfPreview
                title="Preview"
                input={comparison.input}
                render={renderComparison}
                initialScale={1}
                style={style}
            />
            <PdfViewer
                title="PDF"
                source={comparison.pdf}
                toolbar={false}
                initialScale={1}
                style={style}
            />
        </main>
    )
}
