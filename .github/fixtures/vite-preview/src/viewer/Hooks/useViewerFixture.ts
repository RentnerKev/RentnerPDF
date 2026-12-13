import type { PdfSource } from '@rentnerkev/pdf/viewer'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { pdfEngine } from '../../pdf/engine.ts'
import { viewerInvoice } from '../invoice.ts'

type Mode = 'bytes' | 'iframe' | 'document' | 'invalid'

interface PreviewRevision {
    readonly mode: Mode
    readonly large: boolean
    readonly revision: number
    readonly startedAt: number
}

const query = new URLSearchParams(location.search)
const requestedMode = query.get('mode')
const initialMode =
    requestedMode === 'iframe' || requestedMode === 'document'
        ? requestedMode
        : 'bytes'
const invalidPdf = new Uint8Array([0, 1, 2, 3])

export function useViewerFixture() {
    const [preview, setPreview] = useState<PreviewRevision>({
        mode: initialMode,
        large: query.get('size') === 'large',
        revision: 0,
        startedAt: 0,
    })
    const [bytes, setBytes] = useState<Uint8Array>()
    const [errorCode, setErrorCode] = useState('')
    const { large, mode, revision } = preview
    const document = useMemo(
        () => viewerInvoice(large, revision),
        [large, revision],
    )
    const direct = useMemo<PdfSource>(() => ({ document }), [document])
    const source =
        mode === 'document' ? direct : mode === 'invalid' ? invalidPdf : bytes

    useEffect(() => {
        if (mode !== 'bytes') return
        const controller = new AbortController()
        const { signal } = controller
        const generate = async () => {
            try {
                const engine = await pdfEngine()
                const result = await engine.render(document, { signal })
                if (!signal.aborted) setBytes(result)
            } catch (error) {
                if (!signal.aborted) setErrorCode(String(error))
            }
        }
        void generate()
        return () => controller.abort()
    }, [document, mode])

    const changePreview = (nextMode = mode, nextLarge = large) => {
        setErrorCode('')
        setPreview({
            mode: nextMode,
            large: nextLarge,
            revision: revision + 1,
            startedAt: performance.now(),
        })
    }
    const onError = useCallback((error: unknown) => {
        setErrorCode(
            error instanceof Error && 'code' in error
                ? String(error.code)
                : String(error),
        )
    }, [])

    return {
        state: { ...preview, document, source, errorCode },
        handler: {
            revise: () => changePreview(),
            showSingle: () => changePreview('bytes', false),
            showLarge: () => changePreview('bytes', true),
            showInvalid: () => changePreview('invalid'),
            onError,
        },
    }
}
