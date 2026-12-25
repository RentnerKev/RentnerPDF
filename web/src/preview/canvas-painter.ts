import type { PdfPageSize } from '../viewer/Types/viewer.types.ts'
import { findDamage } from './damage.ts'
import { letterheadScale } from './letterhead.ts'
import { PagePainter } from './paint.ts'
import type { Canvas } from './Types/canvas.types.ts'
import type { Op, PreviewPage } from './Types/draw-list.types.ts'
import type { PageView } from './Types/session.types.ts'

/** What a canvas shows. */
interface Painted {
    readonly ops: readonly Op[]
    readonly scale: number
    /** The same operations can draw a letterhead with more pixels. */
    readonly letterheads: number
}

/** Paints pages on canvases of the screen, and only what has changed there. */
export class CanvasPainter {
    readonly #pages = new PagePainter()
    readonly #painted = new WeakMap<Canvas, Painted>()

    /** Whether the canvas can show the page. */
    paint(
        { surface, scale }: PageView,
        page: PreviewPage,
        size: PdfPageSize,
    ): boolean {
        const { ops } = page
        const letterheads = letterheadScale(page)
        const context = surface.getContext('2d', { alpha: false })
        if (context === null) return false
        // The size of the page in the viewer of the exported PDF.
        const width = Math.max(1, Math.ceil(size.width * scale))
        const height = Math.max(1, Math.ceil(size.height * scale))
        const last = this.#painted.get(surface)
        const isSameCanvas =
            last?.scale === scale &&
            surface.width === width &&
            surface.height === height
        const damage = findDamage(
            isSameCanvas && last.letterheads === letterheads
                ? last.ops
                : undefined,
            ops,
        )
        if (!isSameCanvas) {
            surface.width = width
            surface.height = height
        }
        if (damage !== undefined)
            this.#pages.paint(
                context,
                ops,
                scale,
                damage === 'all' ? undefined : damage,
            )
        this.#painted.set(surface, { ops, scale, letterheads })
        return true
    }
}
