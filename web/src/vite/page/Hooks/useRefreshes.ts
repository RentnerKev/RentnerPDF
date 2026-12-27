import { useCallback, useState } from 'react'
import { useDocumentChange } from './useDocumentChange.ts'

/** Counts the changes of the PDF documents. */
export function useRefreshes(): number {
    const [refreshes, setRefreshes] = useState(0)
    const handleChange = useCallback(
        () => setRefreshes((count) => count + 1),
        [],
    )
    useDocumentChange(handleChange)
    return refreshes
}
