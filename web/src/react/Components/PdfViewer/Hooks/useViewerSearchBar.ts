import { type KeyboardEvent, useEffect } from 'react'
import type { ViewerSearch } from '../Types/viewer-search.types.ts'
import { isComposing } from '../viewer-commands.ts'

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
