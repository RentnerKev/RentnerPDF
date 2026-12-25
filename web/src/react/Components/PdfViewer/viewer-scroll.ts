import type {
    ScrollViewport,
    ViewerLayout,
    ViewerPageLayout,
} from './Types/viewer.types.ts'
import {
    pageInset,
    viewerPageProgress,
    viewerScrollHeight,
    type viewerDestination,
} from './viewer-layout.ts'

/**
 * Scrolls to a place on a page, or to its top. Sideways only when the place,
 * or most of the page, is out of sight.
 */
export function scrollToPlace(
    element: ScrollViewport,
    page: ViewerPageLayout,
    { top = 0, left }: ReturnType<typeof viewerDestination>,
): void {
    const offset = Math.min(top, Math.max(0, page.height - 1))
    element.scrollTop = page.top - pageInset + offset

    const center = element.scrollWidth / 2 + page.centerOffset
    const pageLeft = center - page.width / 2
    const targetLeft = left === undefined ? center : pageLeft + left
    const visibleLeft = element.scrollLeft
    const visibleRight = visibleLeft + element.clientWidth
    const visibleWidth =
        Math.min(visibleRight, pageLeft + page.width) -
        Math.max(visibleLeft, pageLeft)
    const horizontalJump =
        left === undefined
            ? visibleWidth < Math.min(page.width, element.clientWidth) / 2
            : targetLeft < visibleLeft + pageInset ||
              targetLeft > visibleRight - pageInset
    if (horizontalJump)
        element.scrollLeft = targetLeft - element.clientWidth / 2
}

/** The middle of the visible part, as a share of the width of the pages. */
export function horizontalCenter(element: ScrollViewport): number {
    return (
        (element.scrollLeft + element.clientWidth / 2) /
        Math.max(1, element.scrollWidth)
    )
}

/**
 * Where to scroll in the layout `target` so that the reader stays at the same
 * place of a page, which `target` shows as `next`.
 */
export function scrollInto(
    target: ViewerLayout,
    element: ScrollViewport,
    page: ViewerPageLayout,
    next: ViewerPageLayout,
    isRotated: boolean,
    isRearranged: boolean,
): { readonly top: number; readonly horizontalCenter: number } {
    const section = isRotated ? 0 : viewerPageProgress(page, element.scrollTop)
    return {
        top: Math.min(
            next.top - pageInset + section * next.height,
            Math.max(
                0,
                viewerScrollHeight(target, element.clientHeight) -
                    element.clientHeight,
            ),
        ),
        horizontalCenter: isRearranged
            ? 0.5 +
              next.centerOffset / Math.max(target.width, element.clientWidth)
            : horizontalCenter(element),
    }
}
