/** @jsxImportSource react */
import { memo, type CSSProperties, type ReactElement } from 'react'
import type {
    PdfOutlineItem,
    PdfPageSize,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import { useOutlineEntry } from '../Hooks/useOutlineEntry.ts'
import { useViewerSidebar } from '../Hooks/useViewerSidebar.ts'
import type {
    PdfViewerSidebarTab,
    ViewerPageNavigation,
    ViewerRotation,
    ViewerSidebarProps,
} from '../Types/viewer.types.ts'
import { ViewerIcon } from './ViewerIcon.tsx'
import { thumbnailRowHeight } from '../viewer-layout.ts'
import type { ViewerPart } from '../viewer-styles.ts'
import {
    thumbnailRow,
    thumbnailScroll,
    ViewerThumbnail,
} from './ViewerThumbnail.tsx'

const sidebar: CSSProperties = {
    display: 'flex',
    flexDirection: 'column',
    minWidth: 0,
    minHeight: 0,
    flexShrink: 0,
}
const tabs: readonly (readonly [PdfViewerSidebarTab, string])[] = [
    ['thumbnails', 'Thumbnails'],
    ['outline', 'Outline'],
    ['comments', 'Comments'],
    ['export', 'Export'],
    ['invoice', 'Invoice'],
]

const ThumbnailButton = memo(function ThumbnailButton({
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
    return (
        <button
            type="button"
            {...part('button', 'thumbnailButton')}
            aria-label={part.text(
                'goToPage',
                `Go to page ${index + 1}`,
                index + 1,
            )}
            aria-current={current ? 'page' : undefined}
            style={thumbnailRow(index)}
            onClick={() => onPage(index)}
        >
            <ViewerThumbnail
                part={part}
                document={document}
                size={size}
                index={index}
                rotation={rotation}
                ratio={ratio}
            />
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
    const { state, handler } = useOutlineEntry()
    const { isExpanded } = state
    const { page, title } = item
    return (
        <li {...part('outlineItem')}>
            <div>
                {item.children.length > 0 && (
                    <button
                        type="button"
                        aria-label={
                            isExpanded
                                ? part.text(
                                      'collapseOutline',
                                      `Collapse ${title}`,
                                      title,
                                  )
                                : part.text(
                                      'expandOutline',
                                      `Expand ${title}`,
                                      title,
                                  )
                        }
                        aria-expanded={isExpanded}
                        {...part('button', 'outlineDisclosure')}
                        onClick={handler.handleToggle}
                    >
                        <ViewerIcon name={isExpanded ? 'down' : 'right'} />
                    </button>
                )}
                {page === undefined ? (
                    <span {...part('outlineLink')}>{title}</span>
                ) : (
                    <button
                        type="button"
                        {...part('button', 'outlineLink')}
                        onClick={() => onPage(page, item.top, item.left)}
                    >
                        {title}
                    </button>
                )}
            </div>
            {isExpanded && (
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
        session,
        sizes,
        tab,
        isHidden,
        activePage,
        rotation,
        ratio,
        goToPage,
        onTab,
        onError,
    } = props
    const { state, handler, refs } = useViewerSidebar(
        document,
        session,
        tab,
        activePage,
        onError,
    )
    const { text } = part
    const outline = state.outline
    const message =
        outline === undefined
            ? text('outlineLoading', 'Loading outline…')
            : outline.items === undefined
              ? text('outlineFailed', 'Could not load the outline.')
              : text('noOutline', 'This PDF has no outline.')

    return (
        <aside
            aria-label={text('sidebar', 'PDF sidebar')}
            {...part('sidebar')}
            hidden={isHidden}
            style={isHidden ? { display: 'none' } : sidebar}
        >
            <div
                role="group"
                aria-label={text('sidebarTabs', 'Sidebar view')}
                {...part('group', 'sidebarTabs')}
            >
                {tabs.map(
                    ([name, label]) =>
                        (name !== 'export' || props.canExportPages) &&
                        (name !== 'comments' || props.canAnnotate) &&
                        (name !== 'invoice' || props.canReadInvoice) && (
                            <button
                                key={name}
                                type="button"
                                aria-pressed={name === tab}
                                {...part('button', 'sidebarTab')}
                                onClick={() => onTab(name)}
                            >
                                {text(`${name}Tab`, label)}
                            </button>
                        ),
                )}
            </div>
            {tab !== 'thumbnails' && tab !== 'outline' ? (
                props.children
            ) : tab === 'thumbnails' ? (
                <div
                    key="thumbnails"
                    role="region"
                    aria-label={text('thumbnailList', 'Page thumbnails')}
                    {...part('thumbnailList')}
                    style={thumbnailScroll}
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
                                    <ThumbnailButton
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
                    aria-label={text('outlineList', 'PDF outline')}
                    style={thumbnailScroll}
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
