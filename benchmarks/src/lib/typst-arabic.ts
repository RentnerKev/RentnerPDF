import fontkit, { type Font } from '@pdf-lib/fontkit'
import { getResolvedPDFJS } from 'unpdf'
import type { getDocumentProxy } from 'unpdf'
import { loadArabicFont } from './assets.ts'

type PdfDocument = Awaited<ReturnType<typeof getDocumentProxy>>
type PdfPage = Awaited<ReturnType<PdfDocument['getPage']>>

interface PdfGlyph {
    readonly fontChar: string
    readonly unicode: string
    readonly width: number
    readonly isInFont: boolean
}

interface PaintedGlyph {
    readonly outline: string
    readonly unicode: string
    readonly x: number
    readonly y: number
    readonly size: number
    readonly width: number
}

interface TextObject {
    origin?: { x: number; y: number } | null
    atOrigin?: boolean
    filled?: boolean
    fontId?: string
    size?: number
}

function upright(matrix: ArrayLike<unknown>): boolean {
    return (
        matrix[0] === 1 &&
        matrix[1] === 0 &&
        matrix[2] === 0 &&
        matrix[3] === -1
    )
}

// Typst rounds coordinates in the PDF content stream.
const positionTolerancePt = 0.01

/** Read the upright, filled text objects emitted by the pinned Typst exporter. */
async function paintedArabic(
    page: PdfPage,
): Promise<PaintedGlyph[] | undefined> {
    const { OPS } = await getResolvedPDFJS()
    const { fnArray, argsArray } = await page.getOperatorList()
    const glyphs: PaintedGlyph[] = []
    const saved: TextObject[] = []
    const fonts = new Map<string, Font>()
    let text: TextObject = {}
    for (const [index, op] of fnArray.entries()) {
        const args = (argsArray[index] ?? []) as readonly unknown[]
        switch (op) {
            case OPS.save:
                saved.push(text)
                text = {}
                break
            case OPS.restore:
                text = saved.pop() ?? {}
                break
            case OPS.transform: {
                const [, , , , x, y] = args
                text.origin =
                    text.origin === undefined &&
                    upright(args) &&
                    typeof x === 'number' &&
                    typeof y === 'number'
                        ? { x, y }
                        : null
                break
            }
            case OPS.setTextMatrix: {
                const matrix = args[0] as ArrayLike<unknown>
                text.atOrigin =
                    upright(matrix) && matrix[4] === 0 && matrix[5] === 0
                break
            }
            case OPS.setTextRenderingMode:
                text.filled = args[0] === 0
                break
            case OPS.setFont:
                text.fontId = args[0] as string
                text.size = args[1] as number
                break
            case OPS.setCharSpacing:
            case OPS.setWordSpacing:
            case OPS.setHScale:
            case OPS.setTextRise:
            case OPS.moveText:
            case OPS.setLeadingMoveText:
            case OPS.nextLine:
            case OPS.setGState:
            case OPS.clip:
            case OPS.eoClip:
                text.origin = null
                break
            case OPS.showText: {
                const { fontId, size, origin } = text
                if (fontId === undefined) break
                const font = page.commonObjs.get(fontId) as {
                    name?: string
                    data?: Uint8Array
                }
                if (!font.name?.endsWith('+NotoNaskhArabic-Regular')) break
                if (
                    saved.length !== 1 ||
                    saved[0]?.origin !== undefined ||
                    !origin ||
                    !size ||
                    !text.atOrigin ||
                    !text.filled ||
                    !font.data
                )
                    return
                let subset = fonts.get(fontId)
                if (!subset) {
                    subset = fontkit.create(font.data)
                    fonts.set(fontId, subset)
                }
                let x = origin.x
                for (const entry of args[0] as readonly (PdfGlyph | number)[]) {
                    if (typeof entry === 'number') {
                        x -= (entry * size) / 1000
                        continue
                    }
                    let outline = ''
                    if (entry.isInFont) {
                        const code = entry.fontChar.codePointAt(0)
                        if (code === undefined) return
                        const glyph = subset.glyphForCodePoint(code)
                        if (glyph.id === 0) return
                        outline = glyph.path.toSVG()
                    } else if (entry.unicode !== ' ') {
                        // PDF.js can keep a space's advance without an outline.
                        return
                    }
                    glyphs.push({
                        outline,
                        unicode: entry.unicode,
                        x,
                        y: origin.y,
                        size,
                        width: entry.width,
                    })
                    x += (entry.width * size) / 1000
                }
                text.origin = null
                break
            }
        }
    }
    return glyphs
}

/**
 * Typst maps both the body and the detached dots to the same Unicode letter
 * (typst/typst#4225). Read the advancing glyphs in RTL order and accept the
 * result only when shaping it reproduces every painted outline and position.
 */
export async function readTypstArabic(
    page: PdfPage,
): Promise<string | undefined> {
    const painted = await paintedArabic(page)
    const first = painted?.[0]
    if (!painted || !first) return
    const reading = painted
        .filter(({ width }) => width > 0)
        .toReversed()
        .map(({ unicode }) => unicode)
        .join('')
    if (!/^(?:\p{Script=Arabic}| )+$/u.test(reading)) return

    const source = fontkit.create(await loadArabicFont())
    const { glyphs, positions } = source.layout(reading)
    const start = positions[0]
    if (glyphs.length !== painted.length || !start) return
    const scale = first.size / source.unitsPerEm
    let x = first.x - start.xOffset * scale
    const y = first.y - start.yOffset * scale
    for (const [index, expected] of glyphs.entries()) {
        const position = positions[index]
        const actual = painted[index]
        if (!position || !actual || actual.size !== first.size) return
        if (
            actual.outline !== expected.path.toSVG() ||
            Math.abs(actual.x - x - position.xOffset * scale) >
                positionTolerancePt ||
            Math.abs(actual.y - y - position.yOffset * scale) >
                positionTolerancePt
        )
            return
        x += position.xAdvance * scale
    }
    return reading
}
