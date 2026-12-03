import { useCallback, useEffect, useRef, useState } from 'react'
import { compileSource } from '../../../lib/document/compile.ts'
import { bindSource } from '../../../lib/document/engine.ts'
import type {
    DocumentModuleState,
    DocumentRenderHandler,
} from '../Types/playground.ts'

const idle: DocumentModuleState = { status: 'idle', problems: [] }

/**
 * Schedules transpilation and module loading. The last document stays while
 * new input fails, so its PDF stays visible. Empty source clears the document.
 */
export function useDocumentModule(): {
    state: DocumentModuleState
    handler: DocumentRenderHandler
} {
    const [module, setModule] = useState(idle)
    const request = useRef<AbortController | undefined>(undefined)
    const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

    const handleCancel = useCallback(() => {
        clearTimeout(timer.current)
        timer.current = undefined
        request.current?.abort()
        request.current = undefined
    }, [])
    useEffect(() => handleCancel, [handleCancel])

    const handleSchedule = useCallback(
        (source: string, debounceMs = 0) => {
            handleCancel()
            const controller = new AbortController()
            const { signal } = controller
            request.current = controller
            const load = async () => {
                timer.current = undefined
                if (source.trim() === '') {
                    setModule(idle)
                    return
                }
                setModule((previous) => ({ ...previous, status: 'loading' }))
                const compiled = await compileSource(source, signal)
                if (compiled === undefined || signal.aborted) return
                const { document, problems } = compiled
                setModule((previous) =>
                    document === undefined
                        ? { ...previous, status: 'failed', problems }
                        : {
                              status: 'ready',
                              document: bindSource(document, signal),
                              problems,
                              signal,
                          },
                )
            }

            if (debounceMs === 0) void load()
            else {
                timer.current = setTimeout(() => {
                    void load()
                }, debounceMs)
            }
        },
        [handleCancel],
    )

    return {
        state: module,
        handler: { handleCancel, handleSchedule },
    }
}
