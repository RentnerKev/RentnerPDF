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
    const [current, setCurrent] = useState({ input, render })
    const [snapshot, setSnapshot] = useState<PreviewSnapshot>()
    const [failure, setFailure] = useState<{ readonly error?: unknown }>({})
    const latest = useLatest({ render, assetBaseUrl, onElementClick })
    const handleError = useViewerErrors(onError)
    // Another function does the same work, another URL does not.
    const isOtherRoute =
        current.render !== render &&
        (typeof current.render === 'string' || typeof render === 'string')
    if (isOtherRoute || !sameDocument(current.input, input))
        setCurrent({ input, render })

    const [session] = useState(
        () =>
            new PreviewSession<typeof current>({
                render(shown, options) {
                    if (typeof shown.render === 'string')
                        return postPreview(shown.render, shown.input, options)
                    // The input of a function never goes to a later URL.
                    const { render: newest } = latest.current
                    const renderInput =
                        typeof newest === 'string' ? shown.render : newest
                    return renderInput(shown.input, options)
                },
                isRemote: (shown) => typeof shown.render === 'string',
                assetBaseUrl: () => latest.current.assetBaseUrl,
                onChange: setSnapshot,
                onError(error) {
                    setFailure({ error })
                    handleError(error)
                },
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
            failure,
        },
        handler: {
            handleError,
            handleElement: onElementClick && handleElement,
        },
    }
}
