import { useEffect, useRef } from 'react'
import type { PdfViewerDocument } from '../../viewer/core.ts'

interface ThumbnailCanvas {
    width: number
    height: number
    getContext(
        type: '2d',
        options: { readonly alpha: boolean },
    ): {
        putImageData(image: object, x: number, y: number): void
    } | null
}

const browser = globalThis as unknown as {
    readonly ImageData: new (
        pixels: Uint8ClampedArray<ArrayBuffer>,
        width: number,
        height: number,
    ) => object
}

export function useViewerThumbnail(
    document: PdfViewerDocument,
    index: number,
    scale: number,
) {
    const canvas = useRef<HTMLCanvasElement>(null)

    useEffect(() => {
        const surface = canvas.current as unknown as ThumbnailCanvas | null
        if (surface === null) return
        const controller = new AbortController()
        const { signal } = controller
        const paint = async () => {
            try {
                const frame = await document.renderPage(index, {
                    scale,
                    signal,
                    priority: 'background',
                })
                if (signal.aborted) return
                const context = surface.getContext('2d', { alpha: false })
                if (context === null) return
                surface.width = frame.width
                surface.height = frame.height
                context.putImageData(
                    new browser.ImageData(
                        frame.rgba,
                        frame.width,
                        frame.height,
                    ),
                    0,
                    0,
                )
            } catch {
                // The page-number button stays usable if this thumbnail fails.
            }
        }
        void paint()
        return () => {
            controller.abort()
            surface.width = 0
            surface.height = 0
        }
    }, [document, index, scale])

    return canvas
}
