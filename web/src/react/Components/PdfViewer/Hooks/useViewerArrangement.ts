import { useCallback, useMemo, useState } from 'react'
import type { PageArrangement } from '../Types/viewer.types.ts'
import { arrangePages } from '../viewer-arrangement.ts'

/** The pages to export. They outlast the sidebar, but not their document. */
export function useViewerArrangement(
    session: object | undefined,
    pageCount: number,
) {
    const initial = useMemo(
        () => ({ session, pages: arrangePages(pageCount) }),
        [session, pageCount],
    )
    const [current, setCurrent] = useState(initial)
    if (current.session !== session || current.pages.order.length !== pageCount)
        setCurrent(initial)

    const arrange = useCallback(
        (change: (pages: PageArrangement) => PageArrangement) =>
            setCurrent((previous) => ({
                ...previous,
                pages: change(previous.pages),
            })),
        [],
    )
    return { pages: current.pages, arrange }
}
