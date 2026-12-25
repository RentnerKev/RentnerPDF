import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { PreviewSession } from '../../../../preview/session.ts'
import type { PreviewSnapshot } from '../../../../preview/Types/session.types.ts'
import { sameDocument } from '../../../same-document.ts'
import type {
    PdfLivePreviewProps,
    PdfPreviewElement,
} from '../Types/live-preview.types.ts'
import type { ViewerDocumentState } from '../../PdfViewer/Types/viewer.types.ts'
import { useViewerErrors } from '../../../Hooks/useViewerErrors.ts'

/** Renders `input` again whenever its content changes. */
export function useLivePreview<Input>({
    input,
    render,
    assetBaseUrl,
    onError,
    onElementClick,
}: PdfLivePreviewProps<Input>) {
    const [current, setCurrent] = useState(() => input)
    const [snapshot, setSnapshot] = useState<PreviewSnapshot>()
    const latest = useRef({ render, assetBaseUrl, onElementClick })
    const handleError = useViewerErrors(onError)
    if (!sameDocument(current, input)) setCurrent(() => input)

    useLayoutEffect(() => {
        latest.current = { render, assetBaseUrl, onElementClick }
    }, [render, assetBaseUrl, onElementClick])

    const [session] = useState(
        () =>
            new PreviewSession<Input>({
                render: (value, options) =>
                    latest.current.render(value, options),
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
