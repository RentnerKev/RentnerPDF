/** @jsxImportSource react */
import { type ReactNode, useState } from 'react'
import type { PreviewRenderOptions } from '../../../../preview/Types/session.types.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
import { renderPages } from '../../../pdf-render.ts'
import type { PdfPreviewProps } from '../Types/live-preview.types.ts'
import { LivePreview } from './LivePreview.tsx'

/** The live preview of a document that the page renders itself. */
export function DocumentPreview({
    document,
    engine,
    ...options
}: PdfPreviewProps): ReactNode {
    // Another engine renders again. All callbacks count as the same one, as
    // with `usePdf`, and the latest is called.
    const input = {
        document,
        engine: typeof engine === 'function' || engine,
    }
    const latest = useLatest(engine)
    const [render] = useState(
        () => (shown: typeof input, request: PreviewRenderOptions) =>
            // Without a document, `PdfPreview` shows the fallback.
            renderPages(shown.document!, latest.current, request),
    )
    return <LivePreview {...options} input={input} render={render} />
}
