import { useEffect, useState } from 'react'
import { renderSource } from '../../../lib/document/render.ts'
import type { DocumentRenderState } from '../Types/playground.ts'

const pdfBlobUrl = (pdf: Uint8Array): string =>
    URL.createObjectURL(
        new Blob([pdf as Uint8Array<ArrayBuffer>], { type: 'application/pdf' }),
    )

/**
 * Renders `source` whenever it changes. Results of an older source that
 * finish late are dropped; the latest PDF stays visible while new input
 * fails, and its blob URL is revoked once a newer one replaces it.
 */
export function useDocumentRender(source: string): DocumentRenderState {
    const [render, setRender] = useState<DocumentRenderState>({
        status: 'loading',
        problems: [],
    })
    const { pdfUrl } = render

    useEffect(() => {
        if (source === '') return
        let current = true
        setRender((previous) => ({ ...previous, status: 'rendering' }))
        const run = async () => {
            const { pdf, stats, problems } = await renderSource(source)
            if (!current) return
            if (pdf === undefined) {
                setRender((previous) => ({
                    ...previous,
                    status: 'failed',
                    problems,
                }))
                return
            }
            const url = pdfBlobUrl(pdf)
            setRender({
                status: 'done',
                problems,
                pdfUrl: url,
                ...(stats === undefined ? {} : { stats }),
            })
        }
        void run()
        return () => {
            current = false
        }
    }, [source])

    useEffect(
        () => () => {
            if (pdfUrl !== undefined) URL.revokeObjectURL(pdfUrl)
        },
        [pdfUrl],
    )

    return render
}
