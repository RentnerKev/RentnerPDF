import { useSyncExternalStore } from 'react'

function subscribe(notify: () => void) {
    document.addEventListener('fullscreenchange', notify)
    return () => document.removeEventListener('fullscreenchange', notify)
}

// Portals attached to the body are hidden while the PDF viewer is fullscreen.
export function useTooltipContainer() {
    return useSyncExternalStore(
        subscribe,
        () => document.fullscreenElement,
        () => null,
    )
}
