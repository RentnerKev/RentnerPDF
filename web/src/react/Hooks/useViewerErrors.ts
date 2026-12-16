import { useCallback, useLayoutEffect, useRef } from 'react'

/** A stable function that calls the latest `onError`. */
export function useViewerErrors(
    onError: ((error: unknown) => void) | undefined,
): (error: unknown) => void {
    const report = useRef(onError)
    useLayoutEffect(() => {
        report.current = onError
    }, [onError])
    return useCallback((error: unknown) => {
        report.current?.(error)
    }, [])
}
