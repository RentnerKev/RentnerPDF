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
        const observer =
            browser.ResizeObserver && new browser.ResizeObserver(check)
        function check() {
            const width = element!.clientWidth
            if (width === 0) return
            observer?.disconnect()
            if (width < narrowViewer) onNarrow()
        }
        observer?.observe(element)
        check()
        return () => observer?.disconnect()
    }, [viewer, wish, onNarrow])
}
