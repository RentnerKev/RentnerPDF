import { useCallback, useState } from 'react'
import type { PdfInitialView } from '../../../../viewer/core.ts'
import type {
    PdfViewerSidebarTab,
    ViewerCover,
    ViewerShellProps,
} from '../Types/viewer.types.ts'

function startTab(sidebar: ViewerShellProps['sidebar']): {
    open: boolean
    tab: PdfViewerSidebarTab
} {
    return typeof sidebar === 'string'
        ? { open: true, tab: sidebar }
        : { open: false, tab: 'thumbnails' }
}

/**
 * Which tab of the sidebar is open. A tab in `missing` gives its place to the
 * page previews.
 */
export function useViewerSidebarTab(
    sidebar: ViewerShellProps['sidebar'],
    missing: Partial<Record<PdfViewerSidebarTab, boolean>>,
    canToggle: boolean,
    cover: ViewerCover,
) {
    const [selected, setSelected] = useState<{
        open: boolean
        tab: PdfViewerSidebarTab
        /** The tab covers the pages and made way for them, without closing. */
        isAside?: boolean
        /** A document asked for the tab. */
        isAsked?: boolean
    }>(() => startTab(sidebar))
    const tab =
        sidebar === false || !selected.open
            ? undefined
            : missing[selected.tab]
              ? 'thumbnails'
              : selected.tab
    const isShown = tab !== undefined && !selected.isAside

    const showTab = useCallback(
        (next: PdfViewerSidebarTab) => setSelected({ open: true, tab: next }),
        [],
    )
    /** A tab that covers the pages makes way for the one to show. */
    const makeWay = useCallback(() => {
        if (cover.current?.())
            setSelected((last) => ({
                open: true,
                // Without the button, only another tab leads back.
                tab: canToggle ? last.tab : 'thumbnails',
                isAside: canToggle,
            }))
    }, [cover, canToggle])
    /** The tab a document asks for, where the app has no other wish. */
    function followTab(asked: PdfInitialView['sidebar']) {
        const isKnown = asked === 'outline' || asked === 'thumbnails'
        const isAsked = typeof sidebar !== 'string' && isKnown && canToggle
        setSelected({ ...startTab(isAsked ? asked : sidebar), isAsked })
    }
    /** Closes the tab that a document asked for. */
    const closeAsked = useCallback(
        () =>
            setSelected((last) =>
                last.isAsked ? { open: false, tab: last.tab } : last,
            ),
        [],
    )
    function toggle() {
        setSelected((last) => ({ open: !isShown, tab: last.tab }))
    }

    return {
        state: { tab, isShown },
        handler: { showTab, makeWay, followTab, closeAsked, toggle },
    }
}
