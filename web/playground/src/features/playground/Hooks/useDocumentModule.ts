import { useCallback, useEffect, useRef, useState } from 'react'
import { compileAppFile, compileSource } from '../../../lib/document/compile.ts'
import { bindSource } from '../../../lib/document/engine.ts'
import type {
    DocumentModuleState,
    DocumentRenderHandler,
    DocumentRequest,
} from '../Types/playground.types.ts'

const idle: DocumentModuleState = { status: 'idle', problems: [] }

function compile(request: DocumentRequest, signal: AbortSignal) {
    return request.kind === 'source'
        ? compileSource(request.source, request.file, signal)
        : compileAppFile(request.id, signal)
}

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
        (next: DocumentRequest, debounceMs = 0) => {
            handleCancel()
            const controller = new AbortController()
            const { signal } = controller
            request.current = controller
            async function load() {
                timer.current = undefined
                if (next.kind === 'source' && next.source.trim() === '') {
                    setModule(idle)
                    return
                }
                setModule((previous) => ({ ...previous, status: 'loading' }))
                const compiled = await compile(next, signal)
                if (compiled === undefined || signal.aborted) return
                const { document, problems, origin, files } = compiled
                const built = files === undefined ? {} : { files }
                setModule((previous) =>
                    document === undefined
                        ? { ...previous, status: 'failed', problems, ...built }
                        : {
                              status: 'ready',
                              document: bindSource(document, signal),
                              problems,
                              signal,
                              origin,
                              ...built,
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
