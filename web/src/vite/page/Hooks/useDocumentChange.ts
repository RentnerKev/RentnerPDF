import { useEffect } from 'react'
import { DOCUMENT_CHANGE } from '../document-change.ts'
import { hot } from '../hot.ts'

/** By then, Fast Refresh has the new modules of the page in place. */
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
