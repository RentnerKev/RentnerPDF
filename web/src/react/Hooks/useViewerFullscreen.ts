import { useLayoutEffect, useState, type RefObject } from 'react'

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

    useLayoutEffect(() => {
        const element = viewer.current as unknown as FullscreenElement | null
        if (element === null) return
        const document = element.ownerDocument
        const update = () => {
            setAvailable(
                document.fullscreenEnabled !== false &&
                    document.exitFullscreen !== undefined &&
                    element.requestFullscreen !== undefined,
            )
            setActive(document.fullscreenElement === element)
        }
        update()
        document.addEventListener('fullscreenchange', update)
        return () => document.removeEventListener('fullscreenchange', update)
    }, [viewer])

    const toggle = () => {
        const element = viewer.current as unknown as FullscreenElement | null
        if (element === null || !available) return
        const document = element.ownerDocument
        const request =
            document.fullscreenElement === element
                ? document.exitFullscreen?.()
                : element.requestFullscreen?.()
        void request?.catch(onError)
    }

    return { available, active, toggle }
}
