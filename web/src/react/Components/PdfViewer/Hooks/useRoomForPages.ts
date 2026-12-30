import { useLayoutEffect, type RefObject } from 'react'
import type { ScrollViewport } from '../Types/viewer.types.ts'
import { narrowViewer } from '../viewer-layout.ts'

const browser = globalThis as unknown as {
    readonly ResizeObserver?: new (onResize: () => void) => {
        observe(element: ScrollViewport): void
        disconnect(): void
    }
}

/**
 * Calls `onNarrow` for a new `wish` if the tab that it opened leaves little
 * room for the pages. In a hidden viewer, it waits until there is a width.
 */
export function useRoomForPages(
    viewer: RefObject<HTMLElement | null>,
    wish: object | undefined,
    onNarrow: () => void,
): void {
    useLayoutEffect(() => {
        const element = viewer.current as ScrollViewport | null
        if (element === null || wish === undefined) return
        const { clientWidth } = element
        if (clientWidth > 0) {
            if (clientWidth < narrowViewer) onNarrow()
            return
        }
        if (browser.ResizeObserver === undefined) return
        const observer = new browser.ResizeObserver(() => {
            if (element.clientWidth === 0) return
            observer.disconnect()
            if (element.clientWidth < narrowViewer) onNarrow()
        })
        observer.observe(element)
        return () => observer.disconnect()
    }, [viewer, wish, onNarrow])
}
