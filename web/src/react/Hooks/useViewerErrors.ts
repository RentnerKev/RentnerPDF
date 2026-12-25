import { useCallback } from 'react'
import { useLatest } from './useLatest.ts'

/** A stable function that calls the latest `onError`. */
export function useViewerErrors(
    onError: ((error: unknown) => void) | undefined,
): (error: unknown) => void {
    const report = useLatest(onError)
    return useCallback(
        (error: unknown) => {
            report.current?.(error)
        },
        [report],
    )
}
