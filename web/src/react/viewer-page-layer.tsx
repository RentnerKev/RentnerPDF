/** @jsxImportSource react */
import {
    memo,
    useEffect,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type CSSProperties,
    type ReactElement,
    type ReactNode,
} from 'react'
import type {
    PdfPageContent,
    PdfTextRun,
    PdfViewerDocument,
} from '../viewer/core.ts'
import { ViewerFields } from './viewer-fields.tsx'
import type { PdfViewerPageProps } from './Types/viewer.ts'
import type { PdfSearchMatch } from './viewer-search.ts'
import { safeViewerLink } from './viewer-links.ts'

import type { ViewerPart } from './viewer-styles.ts'

interface LayerProps extends PdfViewerPageProps {
    readonly scale: number
}

interface TextElement {
    readonly offsetWidth: number
    readonly style: { transform: string }
}

const linkStyle: CSSProperties = {
    position: 'absolute',
    display: 'block',
}

function markedText(
    part: ViewerPart,
    run: PdfTextRun,
    index: number,
    matches: readonly PdfSearchMatch[] | undefined,
    active: PdfSearchMatch | undefined,
): ReactNode {
    if (!matches) return run.text
    const children: ReactNode[] = []
    let cursor = 0
    for (const match of matches) {
        const start = index === match.firstRun ? match.start : 0
        const end = index === match.lastRun ? match.end : run.text.length
        if (start > cursor) children.push(run.text.slice(cursor, start))
        const current = match === active
        children.push(
            <mark
                key={start}
                data-current={current}
                {...(current
                    ? part('highlight', 'activeHighlight')
                    : part('highlight'))}
                style={{ color: 'transparent' }}
            >
                {run.text.slice(start, end)}
            </mark>,
        )
        cursor = end
    }
    if (cursor < run.text.length) children.push(run.text.slice(cursor))
    return children
}

const TextLayer = memo(function TextLayer({
    part,
    runs,
    scale,
    page,
    matches,
    active,
}: {
    readonly part: ViewerPart
    readonly runs: readonly PdfTextRun[]
    readonly scale: number
    readonly page: number
    readonly matches: readonly PdfSearchMatch[]
    readonly active: PdfSearchMatch | undefined
}): ReactElement {
    const layer = useRef<HTMLDivElement>(null)
    const highlights = useMemo(() => {
        const grouped = new Map<number, PdfSearchMatch[]>()
        for (const match of matches) {
            if (match.page !== page) continue
            for (let i = match.firstRun; i <= match.lastRun; i++) {
                const items = grouped.get(i)
                if (items) items.push(match)
                else grouped.set(i, [match])
            }
        }
        return grouped
    }, [page, matches])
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
    }, [runs, scale])
    return (
        <div
            ref={layer}
            {...part('textLayer')}
            data-text-layer=""
            style={{
                position: 'absolute',
                inset: 0,
                userSelect: 'text',
                color: 'transparent',
                lineHeight: 1,
                fontFamily: 'sans-serif',
                whiteSpace: 'pre',
                letterSpacing: 'normal',
                wordSpacing: 'normal',
                forcedColorAdjust: 'none',
            }}
        >
            {runs.map((run, i) => (
                <span
                    {...part('textRun')}
                    key={i}
                    style={{
                        position: 'absolute',
                        left: run.x * scale,
                        top: run.y * scale,
                        fontSize: run.height * scale,
                        lineHeight: 1,
                        transformOrigin: 'left top',
                    }}
                >
                    {markedText(part, run, i, highlights.get(i), active)}
                </span>
            ))}
        </div>
    )
})

export function ViewerPageLayer({
    part,
    document,
    page,
    search,
    forms,
    scale,
    goToPage,
    onError,
}: LayerProps): ReactElement | null {
    const { index } = page
    const [result, setResult] = useState<{
        pdf: PdfViewerDocument
        index: number
        content: PdfPageContent
    }>()
    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        const extract = async () => {
            try {
                const content = await document.getPageContent(index, { signal })
                if (!signal.aborted)
                    setResult({ pdf: document, index, content })
            } catch (error) {
                if (!signal.aborted) onError(error)
            }
        }
        void extract()
        return () => controller.abort()
    }, [document, index, onError])
    if (result?.pdf !== document || result.index !== index) return null
    const { text, links } = result.content
    return (
        <>
            <TextLayer
                part={part}
                runs={text}
                scale={scale}
                page={index}
                matches={search.matches}
                active={search.active}
            />
            {links.map((link, i) => {
                const style = {
                    ...linkStyle,
                    left: link.x * scale,
                    top: link.y * scale,
                    width: link.width * scale,
                    height: link.height * scale,
                }
                if ('href' in link) {
                    const href = safeViewerLink(link.href)
                    if (!href) return null
                    return (
                        <a
                            {...part('link')}
                            key={i}
                            href={href}
                            target="_blank"
                            rel="noopener noreferrer"
                            aria-label={href}
                            title={href}
                            style={style}
                        />
                    )
                }
                if (
                    !Number.isInteger(link.page) ||
                    link.page < 0 ||
                    link.page >= document.pageCount
                )
                    return null
                return (
                    <a
                        {...part('link')}
                        key={i}
                        href={'#page=' + String(link.page + 1)}
                        aria-label={'Go to page ' + String(link.page + 1)}
                        style={style}
                        onClick={(event) => {
                            event.preventDefault()
                            goToPage(link.page, link.top)
                        }}
                    />
                )
            })}
            <ViewerFields
                fields={result.content.fields}
                forms={forms}
                part={part}
                scale={scale}
            />
        </>
    )
}
