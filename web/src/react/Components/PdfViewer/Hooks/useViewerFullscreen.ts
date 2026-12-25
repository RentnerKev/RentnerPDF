import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type RefObject,
} from 'react'

interface FullscreenDocument {
    readonly fullscreenEnabled?: boolean
    readonly fullscreenElement?: unknown
    exitFullscreen?(): Promise<void>
    addEventListener(event: 'fullscreenchange', listener: () => void): void
    removeEventListener(event: 'fullscreenchange', listener: () => void): void
}

interface FullscreenElement {
    readonly ownerDocument: FullscreenDocument
    requestFullscreen?(): Promise<void>
}

export function useViewerFullscreen(
    viewer: RefObject<HTMLElement | null>,
    onError: (error: unknown) => void,
) {
    const [available, setAvailable] = useState(false)
    const [active, setActive] = useState(false)
    const availableRef = useRef(false)

    useEffect(() => {
        const current = viewer.current as unknown as FullscreenElement | null
        if (current === null) return
        const element = current
        const document = element.ownerDocument
        function update() {
            const nextAvailable =
                document.fullscreenEnabled !== false &&
                document.exitFullscreen !== undefined &&
                element.requestFullscreen !== undefined
            availableRef.current = nextAvailable
            setAvailable(nextAvailable)
            setActive(document.fullscreenElement === element)
        }
        update()
        document.addEventListener('fullscreenchange', update)
        return () => document.removeEventListener('fullscreenchange', update)
    }, [viewer])

    const toggle = useCallback(() => {
        const element = viewer.current as unknown as FullscreenElement | null
        if (element === null || !availableRef.current) return
        const document = element.ownerDocument
        const request =
            document.fullscreenElement === element
                ? document.exitFullscreen?.()
                : element.requestFullscreen?.()
        void request?.catch(onError)
    }, [viewer, onError])

    return useMemo(
        () => ({ available, active, toggle }),
        [available, active, toggle],
    )
}
