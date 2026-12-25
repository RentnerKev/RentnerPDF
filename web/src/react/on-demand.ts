import {
    createElement,
    useCallback,
    useSyncExternalStore,
    type ComponentType,
    type ReactNode,
} from 'react'
import { useViewerErrors } from './Hooks/useViewerErrors.ts'

interface OnDemandProps {
    /** Shown until the code has arrived. */
    readonly fallback?: ReactNode
    /** Called when the code cannot be loaded; the next mount tries again. */
    readonly onError?: (error: unknown) => void
}

function getServerLoaded() {
    return undefined
}

/**
 * A component whose code comes when it is shown for the first time. Compared
 * with `lazy`, the page around it survives a failed download, and nothing
 * delays it: React holds back what replaces a Suspense fallback for 300 ms.
 */
export function onDemand<Props extends object>(
    load: () => Promise<ComponentType<Props>>,
): (props: Props & OnDemandProps) => ReactNode {
    let Loaded: ComponentType<Props> | undefined
    function getLoaded() {
        return Loaded
    }

    return function OnDemand(props: Props & OnDemandProps): ReactNode {
        const handleError = useViewerErrors(props.onError)
        const subscribe = useCallback(
            (onChange: () => void): (() => void) => {
                let isCurrent = true
                void (async () => {
                    try {
                        Loaded ??= await load()
                        if (isCurrent) onChange()
                    } catch (error) {
                        if (isCurrent) handleError(error)
                    }
                })()
                return () => {
                    isCurrent = false
                }
            },
            [handleError],
        )
        const Component = useSyncExternalStore(
            subscribe,
            getLoaded,
            getServerLoaded,
        )
        return Component ? createElement(Component, props) : props.fallback
    }
}
