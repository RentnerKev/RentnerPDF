import type { PdfViewerProps } from '@rentnerkev/pdf/viewer'
import { useCallback, useRef, useState } from 'react'
import { refreshedUrl } from '../refreshed-url.ts'
import { useDocumentChange } from './useDocumentChange.ts'

/** The props of a viewer that loads its URL again and stays at its page. */
export function useRefreshedViewer(props: PdfViewerProps): PdfViewerProps {
    const { source, page, onPageChange } = props
    const url =
        typeof source === 'string' || source instanceof URL
            ? String(source)
            : undefined
    const shown = useRef({ url, page })
    const [refresh, setRefresh] = useState({ count: 0, url, page })

    const handleChange = useCallback(
        () =>
            setRefresh(({ count }) => ({
                count: count + 1,
                ...shown.current,
            })),
        [],
    )
    useDocumentChange(handleChange)

    function handlePageChange(next: number) {
        shown.current = { url, page: next }
        onPageChange?.(next)
    }

    // Bytes and documents of the page are new props after a change.
    if (url === undefined) return props
    return {
        ...props,
        source: refreshedUrl(url, refresh.count),
        // Another URL starts at the first page.
        page: page ?? (refresh.url === url ? refresh.page : undefined),
        onPageChange: handlePageChange,
    }
}
