import { useLayoutEffect, useMemo, useRef } from 'react'
import type { PdfTextRun } from '../../../../viewer/core.ts'
import type { PdfSearchMatch } from '../Types/viewer-search.types.ts'
import type { ViewerPart } from '../viewer-styles.ts'

// The package also typechecks without the DOM library.
interface TextElement {
    readonly offsetWidth: number
    readonly style: { transform: string }
}

const emptyHighlights: ReadonlyMap<number, readonly PdfSearchMatch[]> =
    new Map()

/** Groups the matches by text run and fits the runs to the drawn glyphs. */
export function useViewerTextLayer(
    part: ViewerPart,
    runs: readonly PdfTextRun[],
    scale: number,
    matches: readonly PdfSearchMatch[],
) {
    const layer = useRef<HTMLDivElement>(null)
    const highlights = useMemo(() => {
        if (matches.length === 0) return emptyHighlights
        const grouped = new Map<number, PdfSearchMatch[]>()
        for (const match of matches) {
            for (let i = match.firstRun; i <= match.lastRun; i++) {
                const items = grouped.get(i)
                if (items) items.push(match)
                else grouped.set(i, [match])
            }
        }
        return grouped
    }, [matches])

    useLayoutEffect(() => {
        const node = layer.current as {
            children: ArrayLike<TextElement>
        } | null
        if (!node) return
        // Measure natural text widths together before writing any transforms.
        // The canvas supplies the glyphs; the browser supplies caret positions.
        const widths = Array.from(node.children, (child) => child.offsetWidth)
        runs.forEach((run, i) => {
            const width = widths[i]
            const element = node.children[i]
            if (element && width)
                element.style.transform =
                    'rotate(' +
                    (run.angle ?? 0) +
                    'deg) scaleX(' +
                    (run.width * scale) / width +
                    ')'
        })
    }, [runs, scale, part])

    return { state: { highlights }, refs: { layer } }
}
