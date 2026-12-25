// One revision of a live preview as a document of the viewer.
import { paintPageView } from '../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../viewer/Types/document.types.ts'
import type {
    PdfFileOptions,
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
    PdfPageOptions,
    PdfPageSize,
    PdfTextRun,
    RenderPageOptions,
} from '../viewer/Types/viewer.types.ts'
import type { PreviewCache } from './cache.ts'
import { createSurface } from './surface.ts'
import type { Canvas } from './Types/canvas.types.ts'
import type { PreviewPage } from './Types/draw-list.types.ts'

/** What a document asks its session for. */
export interface PageSource {
    readonly cache: PreviewCache
    load(
        document: LiveDocument,
        index: number,
        options: PdfPageOptions,
    ): Promise<PreviewPage>
    paint(
        document: LiveDocument,
        surface: Canvas,
        index: number,
        options: RenderPageOptions,
    ): Promise<boolean>
    export(document: LiveDocument, options: PdfFileOptions): Promise<Blob>
}

/** Whether two revisions have the same pages, apart from their content. */
export function sameSizes(
    a: readonly PdfPageSize[],
    b: readonly PdfPageSize[],
): boolean {
    return (
        a.length === b.length &&
        a.every(
            ({ width, height }, index) =>
                width === b[index]?.width && height === b[index]?.height,
        )
    )
}

const contents = new WeakMap<PreviewPage, PdfPageContent>()

/** Selectable text and links; the same object for an unchanged page. */
export function pageContent(page: PreviewPage): PdfPageContent {
    const known = contents.get(page)
    if (known !== undefined) return known
    const text: PdfTextRun[] = []
    for (const op of page.ops) {
        if (op.op !== 'glyphs' || op.text.trim() === '') continue
        const x = op.xs[0] ?? op.end
        text.push({
            text: op.text,
            x,
            y: op.baseline - op.face.ascent * op.size,
            width: op.end - x,
            height: (op.face.ascent + op.face.descent) * op.size,
        })
    }
    const content: PdfPageContent = {
        text: [...text, ...page.texts],
        links: page.links,
        // The page shows the values; a preview has no fields to fill in.
        fields: [],
    }
    contents.set(page, content)
    return content
}

export class LiveDocument implements InternalViewerDocument {
    readonly isEncrypted = false
    /** The input of this revision, which an export renders again. */
    readonly input: unknown
    readonly sizes: readonly PdfPageSize[]
    readonly outline: readonly PdfOutlineItem[]
    /** The pages to keep: the visible ones and their neighbors. */
    readonly pages: Map<number, PreviewPage>
    readonly #hashes = new Map<number, string>()
    readonly #source: PageSource

    constructor(
        source: PageSource,
        input: unknown,
        sizes: readonly PdfPageSize[],
        outline: readonly PdfOutlineItem[],
        pages: ReadonlyMap<number, PreviewPage>,
    ) {
        this.#source = source
        this.input = input
        this.sizes = sizes
        this.outline = outline
        this.pages = new Map(pages)
        this.remember(pages)
    }

    get pageCount(): number {
        return this.sizes.length
    }

    /** Takes in pages that the cache may drop again. */
    remember(pages: ReadonlyMap<number, PreviewPage>): void {
        for (const [index, page] of pages) this.#hashes.set(index, page.hash)
    }

    /** The content of a page when this browser has it. */
    page(index: number): PreviewPage | undefined {
        const kept = this.pages.get(index)
        if (kept !== undefined) return kept
        const hash = this.#hashes.get(index)
        return hash === undefined
            ? undefined
            : this.#source.cache.pages.get(hash)
    }

    getPageSize(index: number): PdfPageSize {
        const size = this.sizes[index]
        if (size === undefined)
            throw new RangeError('PDF page index is out of range')
        return size
    }

    getOutline(): Promise<readonly PdfOutlineItem[]> {
        return Promise.resolve(this.outline)
    }

    /** A preview does not write the files of a document. */
    getInvoiceFile(): Promise<undefined> {
        return Promise.resolve(undefined)
    }

    async getPageContent(
        index: number,
        options: PdfPageOptions = {},
    ): Promise<PdfPageContent> {
        return pageContent(
            this.page(index) ?? (await this.#source.load(this, index, options)),
        )
    }

    getPdfBlob(options: PdfFileOptions = {}): Promise<Blob> {
        return this.#source.export(this, options)
    }

    [paintPageView](
        surface: object,
        index: number,
        options: RenderPageOptions,
    ): Promise<boolean> {
        return this.#source.paint(this, surface as Canvas, index, options)
    }

    async renderPage(
        index: number,
        options: RenderPageOptions = {},
    ): Promise<PdfPageFrame> {
        const context = createSurface(1, 1, { alpha: false })
        await this.#source.paint(this, context.canvas, index, {
            ...options,
            priority: 'background',
        })
        const { width, height } = context.canvas
        const { data } = context.getImageData(0, 0, width, height)
        return { width, height, rgba: data }
    }

    /** The session outlives its documents; there is nothing to release. */
    close(): void {}
}
