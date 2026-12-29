import {
    createElement,
    useCallback,
    useState,
    useSyncExternalStore,
    type ComponentType,
    type ReactNode,
} from 'react'
import { useLatest } from './Hooks/useLatest.ts'
import { placeholder } from './placeholder.ts'
import type { PlaceholderProps } from './Types/preview.types.ts'

/** Shows `fallback` until the code has arrived, or `error` if it does not. */
interface OnDemandProps extends PlaceholderProps {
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
        const [state, setState] = useState<{ readonly error?: unknown }>({})
        const onError = useLatest(props.onError)
        const subscribe = useCallback(
            (onChange: () => void): (() => void) => {
                let isCurrent = true
                void (async () => {
                    try {
                        Loaded ??= await load()
                        if (isCurrent) onChange()
                    } catch (error) {
                        if (!isCurrent) return
                        setState({ error })
                        onError.current?.(error)
                    }
                })()
                return () => {
                    isCurrent = false
                }
            },
            [onError],
        )
        const Component = useSyncExternalStore(
            subscribe,
            getLoaded,
            getServerLoaded,
        )
        return Component
            ? createElement(Component, props)
            : placeholder(props, state)
    }
}
