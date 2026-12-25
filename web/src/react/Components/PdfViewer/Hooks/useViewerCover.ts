import { useEffect, useLayoutEffect, useRef } from 'react'
import type { ViewerCover, ViewerCoverElement } from '../Types/viewer.types.ts'

interface TabElement extends ViewerCoverElement {
    readonly hidden: boolean
    readonly parentElement: TabElement
    matches(selector: string): boolean
    querySelector(selector: string): TabElement
}

// The package also typechecks without the DOM library.
const browser = globalThis as unknown as {
    getComputedStyle?(element: TabElement): { readonly visibility: string }
}
function isInvisible(element: TabElement) {
    return browser.getComputedStyle?.(element).visibility === 'hidden'
}
function hasFocus(element: TabElement) {
    return element.matches(':focus-within')
}

/**
 * A sidebar tab whose styles hide the pages of a narrow viewer. It tells the
 * viewer when it covers them, and the focus never stays on what is hidden.
 */
export function useViewerCover(
    cover: ViewerCover | undefined,
    isHidden: boolean,
) {
    const panel = useRef<HTMLDivElement>(null)
    const leavesFocus = useRef(false)

    useLayoutEffect(() => {
        const element = panel.current as unknown as TabElement | null
        if (!cover || !element || isHidden) return
        const sidebar = element.parentElement
        return () => {
            // Removed elements do not have it any more.
            leavesFocus.current = hasFocus(sidebar)
        }
    }, [cover, isHidden])

    useEffect(() => {
        const element = panel.current as unknown as TabElement | null
        if (!cover || !element || isHidden) return
        const sidebar = element.parentElement
        const pages = sidebar.parentElement.querySelector(
            '[data-pdf-part~="viewport"]',
        )
        const covering = element
        // An app can hide the viewer as a whole.
        function findCover() {
            return isInvisible(pages) && !isInvisible(covering)
                ? covering
                : undefined
        }
        cover.current = findCover
        if (hasFocus(pages)) findCover()?.focus({ preventScroll: true })
        return () => {
            cover.current = undefined
            if (leavesFocus.current && (sidebar.hidden || !hasFocus(sidebar)))
                pages.focus({ preventScroll: true })
        }
    }, [cover, isHidden])

    return panel
}
