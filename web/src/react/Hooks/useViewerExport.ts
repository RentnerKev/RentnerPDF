import {
    useCallback,
    useState,
    type KeyboardEvent,
    type MouseEvent,
} from 'react'
import type { PageArrangement, ViewerExportProps } from '../Types/viewer.ts'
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

const countPages = (count: number) =>
    count === 1 ? '1 page' : `${count} pages`

/** Says what happened to the selection, for people who cannot see the list. */
function describeChange(
    { selected }: PageArrangement,
    single: (page: number) => string,
    several: string,
): string {
    const [page] = selected
    return selected.size === 1 && page !== undefined
        ? `Page ${page + 1} ${single(page)}`
        : `${countPages(selected.size)} ${several}`
}

export function useViewerExport({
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
    const [message, setMessage] = useState<string>()

    const change = useCallback(
        (next: (pages: PageArrangement) => PageArrangement) => {
            setMessage(undefined)
            arrange(next)
        },
        [arrange],
    )

    const move = (step: -1 | 1) => {
        if (!selected.size) return
        const moved = movePages(pages, step)
        arrange(() => moved)
        setMessage(
            describeChange(
                pages,
                (page) => `is now number ${moved.order.indexOf(page) + 1}`,
                step === -1 ? 'moved up' : 'moved down',
            ),
        )
    }
    const rotate = () => {
        if (!selected.size) return
        const rotated = rotatePages(pages)
        arrange(() => rotated)
        setMessage(
            describeChange(
                pages,
                (page) => `is turned by ${pageRotation(rotated, page)}°`,
                'turned by 90°',
            ),
        )
    }
    const toggleAll = () => change(toggleAllPages)
    const runExport = async () => {
        setMessage(undefined)
        const error = await onExport(exportParts(pages))
        if (error !== undefined) setMessage(describeExportError(error, pages))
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

    const handleKey = (event: KeyboardEvent<HTMLElement>) => {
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

    const isComplete = selected.size === order.length
    return {
        state: {
            ...list.state,
            current,
            isComplete,
            exportLabel:
                files.length > 1
                    ? `Merge ${files.length} PDFs`
                    : selected.size && !isComplete
                      ? `Export ${countPages(selected.size)}`
                      : 'Export all pages',
            status:
                message ??
                (selected.size
                    ? `${selected.size} of ${countPages(order.length)} selected`
                    : 'No pages selected'),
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
            handleAnnounce: setMessage,
        },
        refs: list.refs,
    }
}
