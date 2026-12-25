import { useCallback, useLayoutEffect, useRef, useState } from 'react'
import { thumbnailRowHeight, visibleThumbnailRange } from '../viewer-layout.ts'

interface ListViewport {
    scrollTop: number
    readonly clientHeight: number
}

const browser = globalThis as unknown as {
    readonly ResizeObserver?: new (onResize: () => void) => {
        observe(element: ListViewport): void
        disconnect(): void
    }
}

/**
 * Renders the visible rows of a list of thumbnails and scrolls to the row at
 * `current` when it changes.
 */
export function useThumbnailList(
    count: number,
    current: number,
    isShown = true,
) {
    const list = useRef<HTMLDivElement>(null)
    const [range, setRange] = useState<readonly [number, number]>([0, 0])

    const updateRange = useCallback(
        (scrollTop: number, clientHeight: number) => {
            const [first, end] = visibleThumbnailRange(
                count,
                scrollTop,
                clientHeight,
            )
            setRange((previous) =>
                previous[0] === first && previous[1] === end
                    ? previous
                    : [first, end],
            )
        },
        [count],
    )

    const handleScroll = useCallback(() => {
        const element = list.current as ListViewport | null
        if (element === null) return
        updateRange(element.scrollTop, element.clientHeight)
    }, [updateRange])

    useLayoutEffect(() => {
        const element = list.current as ListViewport | null
        if (element === null) return
        const observer =
            browser.ResizeObserver === undefined
                ? undefined
                : new browser.ResizeObserver(handleScroll)
        observer?.observe(element)
        return () => observer?.disconnect()
    }, [isShown, handleScroll])

    useLayoutEffect(() => {
        const element = list.current as ListViewport | null
        if (element === null) return
        let scrollTop = element.scrollTop
        const height = element.clientHeight
        const top = current * thumbnailRowHeight
        if (top < scrollTop) {
            scrollTop = top
            element.scrollTop = scrollTop
        } else if (top + thumbnailRowHeight > scrollTop + height) {
            scrollTop = top + thumbnailRowHeight - height
            element.scrollTop = scrollTop
        }
        updateRange(scrollTop, height)
    }, [current, isShown, updateRange])

    return {
        state: { first: range[0], end: range[1] },
        handler: { handleScroll },
        refs: { list },
    }
}
