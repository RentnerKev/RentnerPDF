import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type {
    PdfViewerProps,
    ViewerPageNavigation,
} from '../Types/viewer.types.ts'
import { normalizeViewerPage } from '../viewer-layout.ts'

/** How long an app may take to answer a report with the same page. */
const answerTime = 1_000

/**
 * Connects the page at the top of the viewport with the app: a new `page`
 * moves the viewer, and `onPageChange` reports where the reader went.
 */
export function useViewerPageControl(
    { page, onPageChange }: Pick<PdfViewerProps, 'page' | 'onPageChange'>,
    session: object | undefined,
    pageCount: number,
    activePage: number,
    goToPage: ViewerPageNavigation,
): void {
    const [checks, setChecks] = useState(0)
    const report = useRef(onPageChange)
    const applied = useRef<{ session: object; page: number | undefined }>(
        undefined,
    )
    /** The page the app knows about, counted from 1. */
    const known = useRef(page ?? 1)
    /** A move that the viewer has not finished. */
    const move = useRef<{ from: number; to: number }>(undefined)
    /** When the app heard of the pages it has not answered yet. */
    const reports = useRef(new Map<number, number>())

    useLayoutEffect(() => {
        report.current = onPageChange
    }, [onPageChange])

    useLayoutEffect(() => {
        if (session === undefined || pageCount === 0) return
        const last = applied.current
        const isNewDocument = last?.session !== session
        if (!isNewDocument && last?.page === page) return
        if (page === undefined) {
            applied.current = { session, page }
            // Every document opens at its first page.
            if (isNewDocument) move.current = { from: activePage, to: 0 }
            return
        }

        const isThere = !isNewDocument && page === activePage + 1
        const reported = reports.current.get(page)
        if (!isNewDocument && !isThere && reported !== undefined) {
            // A late answer must not pull a scrolling reader back. Without a
            // later one, the app means this page.
            const rest = reported + answerTime - Date.now()
            if (rest > 0) {
                const timer = setTimeout(
                    () => setChecks((count) => count + 1),
                    rest,
                )
                return () => clearTimeout(timer)
            }
        }

        applied.current = { session, page }
        reports.current.clear()
        known.current = page
        if (isThere) return
        const to = normalizeViewerPage(page, pageCount) - 1
        move.current = { from: activePage, to }
        if (isNewDocument || to !== activePage) goToPage(to)
    }, [page, session, pageCount, activePage, goToPage, checks])

    useEffect(() => {
        if (session === undefined || pageCount === 0) return
        const { current: moving } = move
        if (moving !== undefined) {
            if (activePage === moving.from && activePage !== moving.to) return
            move.current = undefined
        }
        const current = activePage + 1
        if (current === known.current) return
        known.current = current
        reports.current.set(current, Date.now())
        report.current?.(current)
    }, [page, session, pageCount, activePage])
}
