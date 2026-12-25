import { useLayoutEffect, useRef, useState } from 'react'
import type {
    PdfViewerDocument,
    RenderPageOptions,
} from '../../../../viewer/core.ts'
import {
    paintPageView,
    renderPageView,
} from '../../../../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../../../../viewer/Types/document.types.ts'
import type { PdfViewerPageProps } from '../Types/viewer.types.ts'

export interface BrowserCanvas {
    width: number
    height: number
    getContext(
        type: '2d',
        options: { readonly alpha: boolean },
    ): {
        putImageData(image: object, x: number, y: number): void
        drawImage(image: object, x: number, y: number): void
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
    const paint = internal[paintPageView]
    if (paint !== undefined)
        return paint.call(document, surface, index, options)
    // The worker is fast at bitmaps of one size, which thumbnails between the
    // pages would change.
    const kind = options.priority === 'visible' ? 'bitmap' : undefined
    const frame = internal[renderPageView]
        ? await internal[renderPageView](index, { ...options, kind })
        : await document.renderPage(index, options)
    if (options.signal?.aborted) return false
    const context = surface.getContext('2d', { alpha: false })
    if (context === null) return false
    const { width, height } = frame
    const image =
        'bitmap' in frame
            ? frame.bitmap
            : new browser.ImageData(frame.rgba, width, height)
    if (surface.width !== width || surface.height !== height) {
        surface.width = width
        surface.height = height
    }
    if ('bitmap' in frame) context.drawImage(image, 0, 0)
    else context.putImageData(image, 0, 0)
    return true
}

export function usePdfViewerPage({
    document,
    session,
    page,
    onError,
}: Pick<PdfViewerPageProps, 'document' | 'session' | 'page' | 'onError'>) {
    const { index, renderScale } = page
    const canvas = useRef<HTMLCanvasElement>(null)
    const [frame, setFrame] = useState<{
        readonly session: object
        readonly document: PdfViewerDocument
        readonly scale: number
        readonly status: 'painted' | 'failed'
    }>()

    // The canvas shows its pixels as soon as they are painted. Clear them
    // when the session changes so a new document never shows stale pages. A
    // newer revision of the same document paints over the last one.
    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        return () => {
            surface.width = 0
            surface.height = 0
        }
    }, [session])

    useLayoutEffect(() => {
        const surface = canvas.current as unknown as BrowserCanvas | null
        if (surface === null) return
        const controller = new AbortController()
        async function paint(target: BrowserCanvas) {
            try {
                const ok = await paintCanvasFrame(document, target, index, {
                    signal: controller.signal,
                    scale: renderScale,
                    priority: 'visible',
                })
                if (controller.signal.aborted) return
                if (!ok)
                    throw new Error('Could not create a PDF canvas context')
                setFrame((last) =>
                    last?.session === session &&
                    last.scale === renderScale &&
                    last.status === 'painted'
                        ? last
                        : {
                              session,
                              document,
                              scale: renderScale,
                              status: 'painted',
                          },
                )
            } catch (error) {
                if (controller.signal.aborted) return
                // A revision that fails leaves the last one on the screen.
                const isRevision = session !== document
                if (!isRevision) {
                    target.width = 0
                    target.height = 0
                }
                setFrame((last) =>
                    isRevision &&
                    last?.session === session &&
                    last.status === 'painted'
                        ? last
                        : {
                              session,
                              document,
                              scale: renderScale,
                              status: 'failed',
                          },
                )
                onError(error)
            }
        }
        void paint(surface)
        return () => controller.abort()
    }, [document, session, index, renderScale, onError])

    return {
        state: {
            painted: frame?.session === session && frame.status === 'painted',
            failed:
                frame?.document === document &&
                frame.scale === renderScale &&
                frame.status === 'failed',
        },
        refs: { canvas },
    }
}
