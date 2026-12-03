import { createElement, type ReactNode } from 'react'
import type { PdfPreviewProps } from './Types/preview.ts'
import { usePdf } from './use-pdf.ts'

/**
 * Shows a document in the browser's PDF viewer: `usePdf` and an `<iframe>`
 * of its object URL. The previous PDF stays visible while a newer document
 * renders; each PDF gets a fresh frame, so the frame's history stays
 * empty. A missing document shows the fallback. Other props go to the
 * `<iframe>`.
 *
 * ```tsx
 * <PdfPreview document={<Invoice invoice={invoice} />} engine={engine} className="h-full w-full" />
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `usePdf`.
 */
export function PdfPreview({
    document,
    engine,
    debounceMs,
    fallback = null,
    title = 'PDF preview',
    ...frame
}: PdfPreviewProps): ReactNode {
    const { state } = usePdf(document, { engine, debounceMs })

    return state.url === undefined
        ? fallback
        : createElement('iframe', {
              ...frame,
              key: state.url,
              src: state.url,
              title,
          })
}
