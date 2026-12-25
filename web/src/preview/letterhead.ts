// Letterheads from an engine without a rasterizer: it sends the PDF page, and
// the engine of the PDF viewer draws it.
import { renderPageView } from '../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../viewer/Types/document.types.ts'
import { browser } from './surface.ts'
import type { PdfPicture, PreviewPage } from './Types/draw-list.types.ts'

/** A little less than the PDF viewer draws at most. */
const MAX_PIXELS = 16e6

async function draw(
    resource: PdfPicture,
    scale: number,
    assetBaseUrl: string | URL | undefined,
): Promise<void> {
    const { openPdf } = await import('../viewer/client.ts')
    const document: InternalViewerDocument = await openPdf(resource.file, {
        assetBaseUrl,
        cacheBytes: 0,
    })
    try {
        const size = document.getPageSize(resource.page)
        const limit = Math.sqrt(MAX_PIXELS / (size.width * size.height))
        const frame = await document[renderPageView]?.(resource.page, {
            scale: Math.min(scale, limit),
            kind: 'transparent',
        })
        if (frame === undefined) throw new Error('no page renderer')
        const { rgba, width, height } = frame
        resource.bitmap = await browser.createImageBitmap(
            new browser.ImageData(rgba, width, height),
            { premultiplyAlpha: 'premultiply' },
        )
        resource.scale = scale
    } finally {
        document.close()
    }
}

/** Draws the letterheads of `pages` that are missing or too coarse. */
export async function drawLetterheads(
    pages: Iterable<PreviewPage>,
    scale: number,
    assetBaseUrl: string | URL | undefined,
): Promise<void> {
    const pending = new Set<PdfPicture>()
    for (const { resources } of pages)
        for (const resource of resources.values())
            if (
                resource.kind === 'pdf' &&
                (resource.bitmap === undefined || resource.scale < scale)
            )
                pending.add(resource)
    await Promise.all(
        [...pending].map((resource) => draw(resource, scale, assetBaseUrl)),
    )
}

function letterheadsOf(page: PreviewPage) {
    return [...page.resources.values()].filter(
        (resource) => resource.kind !== 'graphic',
    )
}

/** The pixels per point of the coarsest letterhead of a page. */
export function letterheadScale(page: PreviewPage): number {
    return Math.min(...letterheadsOf(page).map(({ scale }) => scale))
}

/** The letterheads of a page do not get sharper than now below `scale`. */
export function settleLetterheads(page: PreviewPage, scale: number): void {
    for (const resource of letterheadsOf(page))
        resource.scale = Math.max(resource.scale, scale)
}
