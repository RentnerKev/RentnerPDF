import { useEffect, useRef } from 'react'
import type { PdfViewerDocument } from '../../../../viewer/core.ts'
import type { BrowserCanvas } from '../Types/viewer.types.ts'
import { paintCanvasFrame } from './usePdfViewerPage.ts'

export function useViewerThumbnail(
    document: PdfViewerDocument,
    index: number,
    scale: number,
) {
    const canvas = useRef<HTMLCanvasElement>(null)

    useEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (!surface) return
        return () => {
            surface.width = 0
            surface.height = 0
        }
    }, [])

    useEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (!surface) return
        const controller = new AbortController()
        const timer = setTimeout(() => {
            void paintCanvasFrame(document, surface, index, {
                scale,
                signal: controller.signal,
                priority: 'background',
            }).catch(() => undefined)
        }, 40)
        return () => {
            clearTimeout(timer)
            controller.abort()
        }
    }, [document, index, scale])

    return canvas
}
