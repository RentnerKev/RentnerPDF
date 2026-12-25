import { useCallback, useEffect, useRef, useState } from 'react'
import { listAppFiles } from '../../../lib/dev/app-files.ts'
import { listenToDevServer } from '../../../lib/dev/events.ts'
import type { AppFileSummary } from '../../../lib/dev/Types/dev-server.types.ts'
import type {
    DevServerOptions,
    DevServerState,
} from '../Types/playground.types.ts'

/**
 * The development server's side of the page (`bun run playground:dev`):
 * the app files it previews, a reload after the playground was rebuilt,
 * the message of a failed rebuild, and app files rebuilt after changes on
 * disk. Static builds do nothing here.
 */
export function useDevServer(options: DevServerOptions): {
    state: DevServerState
    handler: { handleDismissNotice: () => void }
} {
    const [appFiles, setAppFiles] = useState<readonly AppFileSummary[]>([])
    const [notice, setNotice] = useState<string | undefined>(undefined)
    const callbacks = useRef(options)

    useEffect(() => {
        callbacks.current = options
    }, [options])

    useEffect(() => {
        // Replaced at build time; static builds drop the rest.
        if (process.env.PLAYGROUND_DEV !== 'true') return
        const controller = new AbortController()
        listAppFiles(controller.signal).then(setAppFiles, () => undefined)
        const close = listenToDevServer({
            reload: () => {
                callbacks.current.onReload()
                location.reload()
            },
            'build-failed': ({ message }) => setNotice(message),
            'app-file': ({ id, version }) => {
                setAppFiles((files) =>
                    files.map((entry) =>
                        entry.id === id ? { ...entry, version } : entry,
                    ),
                )
                callbacks.current.onAppFileChange(id)
            },
        })
        return () => {
            controller.abort()
            close()
        }
    }, [])

    const handleDismissNotice = useCallback(() => setNotice(undefined), [])

    return {
        state: { appFiles, ...(notice === undefined ? {} : { notice }) },
        handler: { handleDismissNotice },
    }
}
