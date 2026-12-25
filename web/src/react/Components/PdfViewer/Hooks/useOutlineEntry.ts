import { useState } from 'react'

export function useOutlineEntry() {
    const [isExpanded, setExpanded] = useState(false)
    return {
        state: { isExpanded },
        handler: { handleToggle: () => setExpanded(!isExpanded) },
    }
}
