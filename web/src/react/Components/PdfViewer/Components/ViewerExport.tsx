/** @jsxImportSource react */
import { memo, useId, type MouseEvent, type ReactElement } from 'react'
import type { PdfPageSize, PdfViewerDocument } from '../../../../viewer/core.ts'
import { useViewerExport } from '../Hooks/useViewerExport.ts'
import type {
    ViewerExportProps,
    ViewerPageNavigation,
    ViewerRotation,
} from '../Types/viewer.types.ts'
import { pageRotation } from '../viewer-arrangement.ts'
import { ViewerIcon } from './ViewerIcon.tsx'
import { thumbnailRowHeight } from '../viewer-layout.ts'
import { ViewerMerge } from './ViewerMerge.tsx'
import type { ViewerPart } from '../viewer-styles.ts'
import {
    thumbnailRow,
    thumbnailScroll,
    ViewerThumbnail,
} from './ViewerThumbnail.tsx'
import { viewerButtons } from '../viewer-tooltip.tsx'

const PageOption = memo(function PageOption({
    part,
    id,
    document,
    size,
    page,
    position,
    count,
    rotation,
    ratio,
    isSelected,
    isCurrent,
    onPage,
    goToPage,
}: {
    readonly part: ViewerPart
    readonly id: string
    readonly document: PdfViewerDocument
    readonly size: PdfPageSize
    readonly page: number
    readonly position: number
    readonly count: number
    readonly rotation: ViewerRotation
    readonly ratio: number
    readonly isSelected: boolean
    readonly isCurrent: boolean
    readonly onPage: (page: number, event: MouseEvent) => void
    readonly goToPage: ViewerPageNavigation
}): ReactElement {
    const { text } = part
    const number = page + 1
    return (
        <div
            role="option"
            id={id}
            {...part('pageOption')}
            aria-label={
                rotation
                    ? text(
                          'turnedPage',
                          `Page ${number}, turned by ${rotation}°`,
                          number,
                          rotation,
                      )
                    : text('page', `Page ${number}`, number)
            }
            aria-selected={isSelected}
            aria-posinset={position + 1}
            aria-setsize={count}
            data-current={isCurrent || undefined}
            style={{
                ...thumbnailRow(position),
                cursor: 'pointer',
                userSelect: 'none',
            }}
            onClick={(event) => onPage(page, event)}
            onDoubleClick={() => goToPage(page)}
        >
            <ViewerThumbnail
                part={part}
                document={document}
                size={size}
                index={page}
                rotation={rotation}
                ratio={ratio}
            />
            <span {...part('thumbnailNumber')}>
                {isSelected && '✓ '}
                {number}
            </span>
        </div>
    )
})

/**
 * Selects, reorders and turns pages and exports them as a new PDF, alone or
 * merged with others.
 */
export const ViewerExport = memo(function ViewerExport(
    props: ViewerExportProps,
): ReactElement {
    const { part, document, sizes, ratio, pages, goToPage } = props
    const { state, handler, refs } = useViewerExport(props)
    const id = useId()
    const { text } = part
    const { order, selected } = pages
    if (document.isEncrypted)
        return (
            <p role="status" {...part('sidebarMessage')}>
                {text(
                    'exportEncrypted',
                    'The pages of an encrypted PDF cannot be exported.',
                )}
            </p>
        )

    const button = viewerButtons(part, props.icons)
    return (
        <>
            <div
                role="group"
                aria-label={text('exportControls', 'Selected pages')}
                {...part('group', 'exportControls')}
            >
                {button(
                    'selectPagesButton',
                    state.isComplete ? 'Clear selection' : 'Select all pages',
                    'Control+A Meta+A',
                    false,
                    handler.handleToggleAll,
                    state.isComplete ? 'None' : 'All',
                    false,
                    undefined,
                    state.isComplete ? 'clearPagesButton' : 'selectPagesButton',
                )}
                {button(
                    'movePagesUpButton',
                    'Move selected pages up',
                    'Alt+ArrowUp',
                    !selected.size,
                    handler.handleMoveUp,
                    <ViewerIcon name="arrowUp" />,
                    true,
                )}
                {button(
                    'movePagesDownButton',
                    'Move selected pages down',
                    'Alt+ArrowDown',
                    !selected.size,
                    handler.handleMoveDown,
                    <ViewerIcon name="arrowDown" />,
                    true,
                )}
                {button(
                    'rotatePagesButton',
                    'Rotate selected pages clockwise',
                    'R',
                    !selected.size,
                    handler.handleRotate,
                    <ViewerIcon name="rotate" />,
                    true,
                )}
            </div>
            <div
                role="listbox"
                aria-label={text('pageList', 'Pages to export')}
                aria-multiselectable="true"
                aria-activedescendant={id + state.current}
                {...part('pageList')}
                style={thumbnailScroll}
                ref={refs.list}
                tabIndex={0}
                onScroll={handler.handleScroll}
                onKeyDown={handler.handleKey}
            >
                <div
                    role="presentation"
                    {...part('thumbnailTrack')}
                    style={{
                        position: 'relative',
                        height: order.length * thumbnailRowHeight,
                    }}
                >
                    {order.slice(state.first, state.end).map((page, offset) => (
                        <PageOption
                            key={page}
                            part={part}
                            id={id + page}
                            document={document}
                            size={sizes[page]!}
                            page={page}
                            position={state.first + offset}
                            count={order.length}
                            rotation={pageRotation(pages, page)}
                            ratio={ratio}
                            isSelected={selected.has(page)}
                            isCurrent={page === state.current}
                            onPage={handler.handlePage}
                            goToPage={goToPage}
                        />
                    ))}
                </div>
            </div>
            <div {...part('exportFooter')}>
                <ViewerMerge
                    part={part}
                    icons={props.icons}
                    pages={pages}
                    arrange={props.arrange}
                    announce={handler.handleAnnounce}
                />
                <p role="status" {...part('exportStatus')}>
                    {state.status}
                </p>
                <button
                    type="button"
                    {...part('button', 'exportPagesButton')}
                    disabled={props.isBusy}
                    onClick={handler.handleExport}
                >
                    {state.exportLabel}
                </button>
            </div>
        </>
    )
})
