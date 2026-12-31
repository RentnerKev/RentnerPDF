import type { RenderInput } from '@rentnerkev/pdf'
import { usePdf } from '@rentnerkev/pdf/react'
import type { CSSProperties } from 'react'
import { pdfEngine } from '../../pdf/engine.ts'

/** The PDF in the browser's own viewer, which the timing test compares. */
export function FramePreview({
    document,
    style,
}: {
    readonly document: RenderInput
    readonly style: CSSProperties
}) {
    const { state } = usePdf(document, { engine: pdfEngine, debounceMs: 0 })
    return state.url === undefined ? null : (
        <iframe
            key={state.url}
            src={state.url}
            title="PDF preview"
            style={style}
            onLoad={({ currentTarget }) => {
                currentTarget.dataset.loadedAt = String(performance.now())
            }}
        />
    )
}
