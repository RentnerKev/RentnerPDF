import {
    useCallback,
    useState,
    type KeyboardEvent,
    type MouseEvent,
} from 'react'
import type {
    PageArrangement,
    ViewerExportProps,
} from '../Types/viewer.types.ts'
import type { ViewerMessage } from '../Types/viewer-language.types.ts'
import {
    describeExportError,
    exportParts,
    focusPage,
    movePages,
    pageRotation,
    rotatePages,
    selectPageRange,
    toggleAllPages,
    togglePage,
} from '../viewer-arrangement.ts'
import { useThumbnailList } from './useThumbnailList.ts'

function countPages(count: number) {
    return count === 1 ? '1 page' : `${count} pages`
}

export function useViewerExport({
    part: { text },
    pages,
    arrange,
    activePage,
    goToPage,
    onExport,
}: ViewerExportProps) {
    const { order, selected, files } = pages
    // The list follows the viewer until someone works in it.
    const current = pages.active ?? activePage
    const position = order.indexOf(current)
    const list = useThumbnailList(order.length, position)
    const [message, setMessage] = useState<ViewerMessage>()
    const announce = useCallback(
        (next: ViewerMessage) => setMessage(() => next),
        [],
    )

    const change = useCallback(
        (next: (pages: PageArrangement) => PageArrangement) => {
            setMessage(undefined)
            arrange(next)
        },
        [arrange],
    )

    // The messages say what happened to the selection, for people who cannot
    // see the list.
    const count = selected.size
    const [first = 0] = selected
    const number = first + 1
    function move(step: -1 | 1) {
        if (!count) return
        const moved = movePages(pages, step)
        arrange(() => moved)
        const place = moved.order.indexOf(first) + 1
        announce((text) =>
            count === 1
                ? text(
                      'pageMoved',
                      `Page ${number} is now number ${place}`,
                      number,
                      place,
                  )
                : step === -1
                  ? text('pagesMovedUp', `${count} pages moved up`, count)
                  : text('pagesMovedDown', `${count} pages moved down`, count),
        )
    }
    function rotate() {
        if (!count) return
        const rotated = rotatePages(pages)
        arrange(() => rotated)
        const degrees = pageRotation(rotated, first)
        announce((text) =>
            count === 1
                ? text(
                      'pageTurned',
                      `Page ${number} is turned by ${degrees}°`,
                      number,
                      degrees,
                  )
                : text('pagesTurned', `${count} pages turned by 90°`, count),
        )
    }
    function toggleAll() {
        change(toggleAllPages)
    }
    async function runExport() {
        setMessage(undefined)
        const error = await onExport(exportParts(pages))
        if (error !== undefined) announce(describeExportError(error, pages))
    }

    const handlePage = useCallback(
        (page: number, event: MouseEvent) =>
            change((arranged) =>
                event.shiftKey
                    ? selectPageRange(arranged, page, page)
                    : togglePage(arranged, page),
            ),
        [change],
    )

    function handleKey(event: KeyboardEvent<HTMLElement>) {
        const { key, altKey, shiftKey } = event
        const last = order.length - 1
        const target = {
            ArrowUp: position - 1,
            ArrowDown: position + 1,
            Home: 0,
            End: last,
        }[key]
        if (event.ctrlKey || event.metaKey) {
            if (key.toLowerCase() !== 'a' || altKey || shiftKey) return
            toggleAll()
        } else if (altKey) {
            if (key === 'ArrowUp') move(-1)
            else if (key === 'ArrowDown') move(1)
            else return
        } else if (target !== undefined) {
            const page = order[Math.min(last, Math.max(0, target))]!
            change((arranged) =>
                shiftKey
                    ? selectPageRange(arranged, current, page)
                    : focusPage(arranged, page),
            )
        } else if (key === ' ')
            change((arranged) =>
                shiftKey
                    ? selectPageRange(arranged, current, current)
                    : togglePage(arranged, current),
            )
        else if (key === 'Enter') goToPage(current)
        else if (key.toLowerCase() === 'r' && !shiftKey) rotate()
        else return
        event.preventDefault()
    }

    const isComplete = count === order.length
    return {
        state: {
            ...list.state,
            current,
            isComplete,
            exportLabel:
                files.length > 1
                    ? text(
                          'mergeFiles',
                          `Merge ${files.length} PDFs`,
                          files.length,
                      )
                    : count && !isComplete
                      ? text(
                            'exportSelectedPages',
                            `Export ${countPages(count)}`,
                            count,
                        )
                      : text('exportPagesButton', 'Export all pages'),
            status:
                message?.(text) ??
                (count
                    ? text(
                          'pagesSelected',
                          `${count} of ${countPages(order.length)} selected`,
                          count,
                          order.length,
                      )
                    : text('noPagesSelected', 'No pages selected')),
        },
        handler: {
            handleScroll: list.handler.handleScroll,
            handleKey,
            handlePage,
            handleToggleAll: toggleAll,
            handleMoveUp: () => move(-1),
            handleMoveDown: () => move(1),
            handleRotate: rotate,
            handleExport: () => void runExport(),
            handleAnnounce: announce,
        },
        refs: list.refs,
    }
}
