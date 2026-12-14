/** @jsxImportSource react */
import { memo, useState, type CSSProperties, type ReactElement } from 'react'
import type {
    PdfOutlineItem,
    PdfPageSize,
    PdfViewerDocument,
} from '../viewer/core.ts'
import { useViewerSidebar } from './Hooks/useViewerSidebar.ts'
import { useViewerThumbnail } from './Hooks/useViewerThumbnail.ts'
import type {
    PdfViewerSidebarTab,
    ViewerPageNavigation,
    ViewerRotation,
} from './Types/viewer.ts'
import { thumbnailRowHeight } from './viewer-layout.ts'
import type { ViewerPart } from './viewer-styles.ts'

interface ViewerSidebarProps {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly sizes: readonly PdfPageSize[]
    readonly tab: PdfViewerSidebarTab
    readonly activePage: number
    readonly rotation: ViewerRotation
    readonly ratio: number
    readonly goToPage: ViewerPageNavigation
    readonly onTab: (tab: PdfViewerSidebarTab) => void
    readonly onError: (error: unknown) => void
}

const sidebar: CSSProperties = {
    display: 'flex',
    flexDirection: 'column',
    minWidth: 0,
    minHeight: 0,
    flexShrink: 0,
}
const scroll: CSSProperties = { minHeight: 0, overflow: 'auto', flex: '1 1 0%' }
const thumbnailSize = 100
const thumbnailBoxStyle: CSSProperties = {
    display: 'grid',
    placeItems: 'center',
    width: thumbnailSize,
    height: thumbnailSize,
}

const ViewerThumbnail = memo(function ViewerThumbnail({
    part,
    document,
    size,
    index,
    rotation,
    ratio,
    current,
    onPage,
}: {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly size: PdfPageSize
    readonly index: number
    readonly rotation: ViewerRotation
    readonly ratio: number
    readonly current: boolean
    readonly onPage: ViewerPageNavigation
}): ReactElement {
    const scale = Math.min(1, thumbnailSize / Math.max(size.width, size.height))
    const canvas = useViewerThumbnail(document, index, scale * ratio)
    return (
        <button
            type="button"
            {...part('button', 'thumbnailButton')}
            aria-label={`Go to page ${index + 1}`}
            aria-current={current ? 'page' : undefined}
            style={{
                position: 'absolute',
                top: index * thumbnailRowHeight,
                width: '100%',
                height: thumbnailRowHeight,
                display: 'grid',
                gridTemplateRows: `${thumbnailSize}px auto`,
                justifyItems: 'center',
                alignContent: 'center',
            }}
            onClick={() => onPage(index)}
        >
            <div style={thumbnailBoxStyle}>
                <canvas
                    {...part('thumbnailCanvas')}
                    aria-hidden="true"
                    ref={canvas}
                    width={0}
                    height={0}
                    style={{
                        width: size.width * scale,
                        height: size.height * scale,
                        transform: `rotate(${rotation}deg)`,
                    }}
                />
            </div>
            <span {...part('thumbnailNumber')}>{index + 1}</span>
        </button>
    )
})

function OutlineEntry({
    item,
    part,
    onPage,
}: {
    readonly item: PdfOutlineItem
    readonly part: ViewerPart
    readonly onPage: ViewerPageNavigation
}): ReactElement {
    const [expanded, setExpanded] = useState(false)
    const page = item.page
    return (
        <li {...part('outlineItem')}>
            <div>
                {item.children.length > 0 && (
                    <button
                        type="button"
                        aria-label={`${expanded ? 'Collapse' : 'Expand'} ${item.title}`}
                        aria-expanded={expanded}
                        {...part('button', 'outlineDisclosure')}
                        onClick={() => setExpanded(!expanded)}
                    >
                        {expanded ? '▾' : '▸'}
                    </button>
                )}
                {page === undefined ? (
                    <span {...part('outlineLink')}>{item.title}</span>
                ) : (
                    <button
                        type="button"
                        {...part('button', 'outlineLink')}
                        onClick={() => onPage(page, item.top, item.left)}
                    >
                        {item.title}
                    </button>
                )}
            </div>
            {expanded && (
                <OutlineList
                    items={item.children}
                    part={part}
                    onPage={onPage}
                />
            )}
        </li>
    )
}

const OutlineList = memo(function OutlineList({
    items,
    part,
    onPage,
}: {
    readonly items: readonly PdfOutlineItem[]
    readonly part: ViewerPart
    readonly onPage: ViewerPageNavigation
}): ReactElement {
    return (
        <ul {...part('outlineList')}>
            {items.map((item, index) => (
                <OutlineEntry
                    key={`${index}:${item.title}`}
                    item={item}
                    part={part}
                    onPage={onPage}
                />
            ))}
        </ul>
    )
})

export const ViewerSidebar = memo(function ViewerSidebar(
    props: ViewerSidebarProps,
): ReactElement {
    const {
        part,
        document,
        sizes,
        tab,
        activePage,
        rotation,
        ratio,
        goToPage,
        onTab,
        onError,
    } = props
    const { state, handler, refs } = useViewerSidebar(
        document,
        tab,
        activePage,
        onError,
    )
    const thumbnails = tab === 'thumbnails'
    const outline = state.outline
    const message =
        outline === undefined
            ? 'Loading outline…'
            : outline.items === undefined
              ? 'Could not load the outline.'
              : 'This PDF has no outline.'

    return (
        <aside aria-label="PDF sidebar" {...part('sidebar')} style={sidebar}>
            <div
                role="group"
                aria-label="Sidebar view"
                {...part('group', 'sidebarTabs')}
            >
                <button
                    type="button"
                    aria-pressed={thumbnails}
                    {...part('button', 'sidebarTab')}
                    onClick={() => onTab('thumbnails')}
                >
                    Thumbnails
                </button>
                <button
                    type="button"
                    aria-pressed={!thumbnails}
                    {...part('button', 'sidebarTab')}
                    onClick={() => onTab('outline')}
                >
                    Outline
                </button>
            </div>
            {thumbnails ? (
                <div
                    key="thumbnails"
                    role="region"
                    aria-label="Page thumbnails"
                    {...part('thumbnailList')}
                    style={scroll}
                    ref={refs.thumbnails}
                    onScroll={handler.handleScroll}
                    tabIndex={0}
                >
                    <div
                        {...part('thumbnailTrack')}
                        style={{
                            position: 'relative',
                            height: sizes.length * thumbnailRowHeight,
                        }}
                    >
                        {sizes
                            .slice(state.first, state.end)
                            .map((size, offset) => {
                                const index = state.first + offset
                                return (
                                    <ViewerThumbnail
                                        key={index}
                                        part={part}
                                        document={document}
                                        size={size}
                                        index={index}
                                        rotation={rotation}
                                        ratio={ratio}
                                        current={activePage === index}
                                        onPage={goToPage}
                                    />
                                )
                            })}
                    </div>
                </div>
            ) : (
                <div
                    key="outline"
                    role="region"
                    aria-label="PDF outline"
                    style={scroll}
                    tabIndex={0}
                >
                    {outline?.items?.length ? (
                        <OutlineList
                            items={outline.items}
                            part={part}
                            onPage={goToPage}
                        />
                    ) : (
                        <p role="status" {...part('sidebarMessage')}>
                            {message}
                        </p>
                    )}
                </div>
            )}
        </aside>
    )
})
