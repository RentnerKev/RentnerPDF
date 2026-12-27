import { useEffect, useMemo, useState } from 'react'
import { postPreview } from '../../../../preview/route.ts'
import { PreviewSession } from '../../../../preview/session.ts'
import type { PreviewSnapshot } from '../../../../preview/Types/session.types.ts'
import { useLatest } from '../../../Hooks/useLatest.ts'
import { sameDocument } from '../../../same-document.ts'
import type {
    PdfLivePreviewProps,
    PdfPreviewElement,
} from '../Types/live-preview.types.ts'
import type { ViewerDocumentState } from '../../PdfViewer/Types/viewer.types.ts'
import { useViewerErrors } from '../../../Hooks/useViewerErrors.ts'

/** Renders again whenever the content of `input` or the route changes. */
export function useLivePreview<Input>({
    input,
    render,
    assetBaseUrl,
    onError,
    onElementClick,
}: PdfLivePreviewProps<Input>) {
    const route = typeof render === 'string' ? render : undefined
    const [current, setCurrent] = useState({ input, route })
    const [snapshot, setSnapshot] = useState<PreviewSnapshot>()
    const latest = useLatest({ render, assetBaseUrl, onElementClick })
    const handleError = useViewerErrors(onError)
    if (current.route !== route || !sameDocument(current.input, input))
        setCurrent({ input, route })

    const [session] = useState(
        () =>
            new PreviewSession<typeof current>({
                render(shown, options) {
                    const target = shown.route ?? latest.current.render
                    return typeof target === 'string'
                        ? postPreview(target, shown.input, options)
                        : target(shown.input, options)
                },
                assetBaseUrl: () => latest.current.assetBaseUrl,
                onChange: setSnapshot,
                onError: handleError,
            }),
    )
    const [handleElement] = useState(
        () => (element: PdfPreviewElement) =>
            latest.current.onElementClick?.(element),
    )

    useEffect(() => {
        session.connect()
        return () => session.disconnect()
    }, [session])
    useEffect(() => session.update(current), [session, current])

    const document = snapshot?.kind === 'pages' ? snapshot.document : undefined
    const state = useMemo<ViewerDocumentState | undefined>(
        () =>
            document && {
                status: 'ready',
                document,
                sizes: document.sizes,
                session,
            },
        [document, session],
    )

    return {
        state: {
            document: state,
            pdf: snapshot?.kind === 'pdf' ? snapshot.pdf : undefined,
        },
        handler: {
            handleError,
            handleElement: onElementClick && handleElement,
        },
    }
}
