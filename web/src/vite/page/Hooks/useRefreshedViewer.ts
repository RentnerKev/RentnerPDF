import type { PdfViewerProps } from '@rentnerkev/pdf/viewer'
import { useCallback, useEffect, useRef, useState } from 'react'
import { refreshedUrl } from '../refreshed-url.ts'
import { useDocumentChange } from './useDocumentChange.ts'

interface Refresh {
    readonly count: number
    readonly url: string | undefined
    /** The page on the screen at the last refresh. */
    readonly page?: number | undefined
}

/** The props of a viewer that loads its URL again and stays at its page. */
export function useRefreshedViewer(props: PdfViewerProps): PdfViewerProps {
    const { source, page, onPageChange } = props
    const url =
        typeof source === 'string' || source instanceof URL
            ? String(source)
            : undefined
    const shownPage = useRef<number>(undefined)
    const [refresh, setRefresh] = useState<Refresh>({ count: 0, url })
    // Another URL starts at the first page, also one that was open before.
    if (refresh.url !== url) setRefresh({ count: refresh.count, url })
    useEffect(() => {
        shownPage.current = undefined
    }, [url])

    const handleChange = useCallback(() => {
        const current = shownPage.current
        setRefresh(({ count, url: open }) => ({
            count: count + 1,
            url: open,
            page: current,
        }))
    }, [])
    useDocumentChange(handleChange)

    function handlePageChange(next: number) {
        shownPage.current = next
        onPageChange?.(next)
    }

    // Bytes and documents of the page are new props after a change.
    if (url === undefined) return props
    return {
        ...props,
        source: refreshedUrl(url, refresh.count),
        page: page ?? refresh.page,
        onPageChange: handlePageChange,
    }
}
