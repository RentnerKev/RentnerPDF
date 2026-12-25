import { useEffect, type KeyboardEvent } from 'react'
import { isComposing } from '../viewer-commands.ts'
import type { ViewerSearch } from './useViewerSearch.ts'

export function useViewerSearchBar({ focus, next, previous }: ViewerSearch) {
    useEffect(() => focus(), [focus])

    function handleKey(event: KeyboardEvent) {
        if (event.key === 'Enter' && !isComposing(event)) {
            event.preventDefault()
            event.stopPropagation()
            if (event.shiftKey) previous()
            else next()
        }
    }

    return { handler: { handleKey } }
}
