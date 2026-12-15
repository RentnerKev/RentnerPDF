import { useLayoutEffect, useRef, useState } from 'react'
import type { PdfViewerDocument, RenderPageOptions } from '../../viewer/core.ts'
import {
    renderPageView,
    type InternalViewerDocument,
} from '../../viewer/document.ts'
import type { PdfViewerPageProps } from '../Types/viewer.ts'

export interface BrowserCanvas {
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

export async function paintCanvasFrame(
    document: PdfViewerDocument,
    surface: BrowserCanvas,
    index: number,
    options: RenderPageOptions,
): Promise<boolean> {
    const internal = document as InternalViewerDocument
    const pixels = internal[renderPageView]
        ? await internal[renderPageView](index, options)
        : await document.renderPage(index, options)
    if (options.signal?.aborted) return false
    const context = surface.getContext('2d', { alpha: false })
    if (context === null) return false
    const image = new browser.ImageData(
        pixels.rgba,
        pixels.width,
        pixels.height,
    )
    if (surface.width !== pixels.width || surface.height !== pixels.height) {
        surface.width = pixels.width
        surface.height = pixels.height
    }
    context.putImageData(image, 0, 0)
    return true
}

export function usePdfViewerPage({
    document,
    page,
    onError,
}: Pick<PdfViewerPageProps, 'document' | 'page' | 'onError'>) {
    const { index, renderScale } = page
    const canvas = useRef<HTMLCanvasElement>(null)
    const [frame, setFrame] = useState<{
        readonly document: PdfViewerDocument
        readonly scale: number
        readonly status: 'painted' | 'failed'
    }>()

    // The canvas shows its pixels as soon as they are painted. Clear them
    // when the document changes so a new document never shows stale pages.
    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        return () => {
            surface.width = 0
            surface.height = 0
        }
    }, [document])

    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        const controller = new AbortController()
        const paint = async () => {
            try {
                const ok = await paintCanvasFrame(document, surface, index, {
                    signal: controller.signal,
                    scale: renderScale,
                    priority: 'visible',
                })
                if (controller.signal.aborted) return
                if (!ok)
                    throw new Error('Could not create a PDF canvas context')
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
