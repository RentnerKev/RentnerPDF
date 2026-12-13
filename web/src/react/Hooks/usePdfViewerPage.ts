import { useLayoutEffect, useRef, useState } from 'react'
import type { PdfViewerDocument } from '../../viewer/core.ts'
import type { PdfViewerPageProps } from '../Types/viewer.ts'

interface BrowserCanvas {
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

export function usePdfViewerPage({
    document,
    page,
    onError,
}: PdfViewerPageProps) {
    const { index, renderScale } = page
    const canvas = useRef<HTMLCanvasElement>(null)
    const [frame, setFrame] = useState<{
        readonly document: PdfViewerDocument
        readonly scale: number
        readonly status: 'painted' | 'failed'
    }>()

    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        return () => {
            surface.width = 0
            surface.height = 0
        }
    }, [])

    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        const controller = new AbortController()
        const paint = async () => {
            try {
                const pixels = await document.renderPage(index, {
                    signal: controller.signal,
                    scale: renderScale,
                    priority: 'visible',
                })
                if (controller.signal.aborted) return
                const context = surface.getContext('2d', { alpha: false })
                if (context === null)
                    throw new Error('Could not create a PDF canvas context')
                const image = new browser.ImageData(
                    pixels.rgba,
                    pixels.width,
                    pixels.height,
                )
                surface.width = 0
                surface.height = pixels.height
                surface.width = pixels.width
                context.putImageData(image, 0, 0)
                setFrame({ document, scale: renderScale, status: 'painted' })
            } catch (error) {
                if (controller.signal.aborted) return
                surface.width = 0
                surface.height = 0
                setFrame({ document, scale: renderScale, status: 'failed' })
                onError(error)
            }
        }
        void paint()
        return () => controller.abort()
    }, [document, index, renderScale, onError])

    return {
        state: {
            painted: frame?.document === document && frame.status === 'painted',
            failed:
                frame?.document === document &&
                frame.scale === renderScale &&
                frame.status === 'failed',
        },
        refs: { canvas },
    }
}
