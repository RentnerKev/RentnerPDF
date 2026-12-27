import { useEffect } from 'react'
import { DOCUMENT_CHANGE } from '../document-change.ts'
import { hot } from '../hot.ts'

/**
 * Vite's client loads the new modules of the page before it handles the next
 * message. Fast Refresh needs a moment more to put them in place.
 */
const FAST_REFRESH_MS = 50

/** Calls `onChange`, which has to stay the same, after a document changed. */
export function useDocumentChange(onChange: () => void): void {
    useEffect(() => {
        let timer: ReturnType<typeof setTimeout> | undefined
        function handleChange() {
            clearTimeout(timer)
            timer = setTimeout(onChange, FAST_REFRESH_MS)
        }
        hot?.on(DOCUMENT_CHANGE, handleChange)
        return () => {
            clearTimeout(timer)
            hot?.off(DOCUMENT_CHANGE, handleChange)
        }
    }, [onChange])
}
