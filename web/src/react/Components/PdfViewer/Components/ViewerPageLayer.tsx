/** @jsxImportSource react */
import {
    type CSSProperties,
    memo,
    type ReactElement,
    type ReactNode,
} from 'react'
import type { PdfTextRun } from '../../../../viewer/core.ts'
import { useViewerPageContent } from '../Hooks/useViewerPageContent.ts'
import { useViewerTextLayer } from '../Hooks/useViewerTextLayer.ts'
import type {
    PdfViewerPageProps,
    ViewerPartProps,
} from '../Types/viewer.types.ts'
import { ViewerFields } from './ViewerFields.tsx'
import type { PdfSearchMatch } from '../Types/viewer-search.types.ts'
import type { ViewerPart } from '../viewer-styles.ts'
import { withTooltip } from '../viewer-tooltip.tsx'

interface LayerProps extends Omit<PdfViewerPageProps, 'page'> {
    readonly index: number
    readonly scale: number
}

const textLayerStyle: CSSProperties = {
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
}

const markStyle: CSSProperties = { color: 'transparent' }

const linkStyle: CSSProperties = {
    position: 'absolute',
    display: 'block',
}

function markedText(
    highlightPart: ViewerPartProps,
    activeHighlightPart: ViewerPartProps,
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
                {...(current ? activeHighlightPart : highlightPart)}
                style={markStyle}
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
    matches,
    active,
}: {
    readonly part: ViewerPart
    readonly runs: readonly PdfTextRun[]
    readonly scale: number
    readonly matches: readonly PdfSearchMatch[]
    readonly active: PdfSearchMatch | undefined
}): ReactElement {
    const { state, refs } = useViewerTextLayer(part, runs, scale, matches)
    const textRunPart = part('textRun')
    const highlightPart = part('highlight')
    const activeHighlightPart = part('highlight', 'activeHighlight')

    return (
        <div
            ref={refs.layer}
            {...part('textLayer')}
            data-text-layer=""
            style={textLayerStyle}
        >
            {runs.map((run, i) => (
                <span
                    key={i}
                    {...textRunPart}
                    style={{
                        position: 'absolute',
                        left: run.x * scale,
                        top: run.y * scale,
                        fontSize: run.height * scale,
                        lineHeight: 1,
                        transformOrigin: 'left top',
                    }}
                >
                    {markedText(
                        highlightPart,
                        activeHighlightPart,
                        run,
                        i,
                        state.highlights.get(i),
                        active,
                    )}
                </span>
            ))}
        </div>
    )
})

export const ViewerPageLayer = memo(function ViewerPageLayer({
    part,
    document,
    session,
    Overlay,
    rotation,
    index,
    scale,
    matches,
    activeMatch,
    formValues,
    onFormChange,
    annotationTools,
    annotations,
    isPlacing,
    annotationHandler,
    goToPage,
    onError,
}: LayerProps): ReactElement | null {
    const { content, safeLinks } = useViewerPageContent(
        document,
        session,
        index,
        onError,
    ).state
    const pageCount = document.pageCount
    if (content === undefined) return null
    const linkPart = part('link')
    return (
        <>
            {annotationTools && annotations.length > 0 && (
                <annotationTools.Marks
                    part={part}
                    items={annotations}
                    scale={scale}
                />
            )}
            <TextLayer
                part={part}
                runs={content.text}
                scale={scale}
                matches={matches}
                active={activeMatch}
            />
            {content.links.map((link, i) => {
                const style = {
                    ...linkStyle,
                    left: link.x * scale,
                    top: link.y * scale,
                    width: link.width * scale,
                    height: link.height * scale,
                }
                if ('href' in link) {
                    const href = safeLinks?.[i]
                    if (!href) return null
                    return withTooltip(
                        part,
                        <a
                            key={i}
                            {...linkPart}
                            href={href}
                            target="_blank"
                            rel="noopener noreferrer"
                            aria-label={href}
                            style={style}
                        />,
                    )
                }
                if (
                    !Number.isInteger(link.page) ||
                    link.page < 0 ||
                    link.page >= pageCount
                )
                    return null
                const target = link.page + 1
                return (
                    <a
                        key={i}
                        {...linkPart}
                        href={`#page=${target}`}
                        aria-label={part.text(
                            'goToPage',
                            `Go to page ${target}`,
                            target,
                        )}
                        style={style}
                        onClick={(event) => {
                            event.preventDefault()
                            goToPage(link.page, link.top, link.left)
                        }}
                    />
                )
            })}
            {Overlay !== undefined && (
                <Overlay
                    part={part}
                    document={document}
                    index={index}
                    scale={scale}
                    rotation={rotation}
                    content={content}
                />
            )}
            {content.fields.length > 0 && (
                <ViewerFields
                    fields={content.fields}
                    values={formValues}
                    onChange={onFormChange}
                    part={part}
                    scale={scale}
                />
            )}
            {content.comments?.map((comment, i) => (
                <span
                    key={i}
                    role="note"
                    tabIndex={0}
                    {...part('pageComment')}
                    aria-label={part.text(
                        'pageComment',
                        `Comment: ${comment.text}`,
                        comment.text,
                    )}
                    title={comment.text}
                    style={{
                        position: 'absolute',
                        left: comment.x * scale,
                        top: comment.y * scale,
                        width: comment.width * scale,
                        height: comment.height * scale,
                    }}
                />
            ))}
            {annotationTools && (isPlacing || annotations.length > 0) && (
                <annotationTools.Comments
                    part={part}
                    items={annotations}
                    scale={scale}
                    index={index}
                    rotation={rotation}
                    isPlacing={isPlacing}
                    handler={annotationHandler}
                />
            )}
        </>
    )
})
