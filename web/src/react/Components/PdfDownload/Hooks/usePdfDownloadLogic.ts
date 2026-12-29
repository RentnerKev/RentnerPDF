import { type MouseEvent, useLayoutEffect, useRef, useState } from 'react'
import type { RenderInput } from '../../../../engine/Types/engine.types.ts'
import { resolveRenderer } from '../../../pdf-render.ts'
import { downloadBlob, downloadName } from '../../PdfViewer/viewer-files.ts'
import type {
    PdfDownloadProps,
    PdfDownloadState,
} from '../Types/pdf-download.types.ts'

const idle: PdfDownloadState = { status: 'idle' }

/** Renders the document of the latest click and saves it as a file. */
export function usePdfDownloadLogic({
    document,
    fileName,
    engine,
    error: errorContent,
    onClick,
}: PdfDownloadProps) {
    const [download, setDownload] = useState(idle)
    const request = useRef<AbortController>(undefined)
    const isShown = useRef(false)

    useLayoutEffect(() => {
        isShown.current = true
        return () => {
            isShown.current = false
            if (request.current === undefined) return
            request.current.abort()
            request.current = undefined
            // A hidden Activity keeps its state: the button works again later.
            setDownload(idle)
        }
    }, [])

    async function save(input: RenderInput): Promise<void> {
        const controller = new AbortController()
        const { signal } = controller
        request.current = controller
        setDownload({ status: 'rendering' })
        let next = idle
        try {
            const renderer = await resolveRenderer(engine)
            if (signal.aborted) return
            const { pdf } = await renderer.renderDetailed(input, { signal })
            if (signal.aborted) return
            downloadBlob(
                new Blob([pdf], { type: 'application/pdf' }),
                downloadName(undefined, fileName),
            )
        } catch (error) {
            if (signal.aborted) return
            next = { status: 'failed', error }
            if (errorContent === undefined) console.error(error)
        }
        request.current = undefined
        setDownload(next)
    }

    function handleClick(event: MouseEvent<HTMLButtonElement>): void {
        if (request.current !== undefined) return
        onClick?.(event)
        // `onClick` can also remove the button from the page.
        if (event.defaultPrevented || !isShown.current) return
        if (document !== null && document !== undefined) void save(document)
    }

    return {
        state: { download },
        handler: { handleClick },
    }
}
