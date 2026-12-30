/** @jsxImportSource react */
import type { ReactNode } from 'react'
import { useLivePreview } from '../Hooks/useLivePreview.ts'
import { usePdfFrame } from '../Hooks/usePdfFrame.ts'
import { usePdfViewerAppearance } from '../../PdfViewer/Hooks/usePdfViewerAppearance.ts'
import { onDemand } from '../../../on-demand.ts'
import { placeholder } from '../../../placeholder.ts'
import { ElementContext, PageElements } from './PageElements.tsx'
import type { PdfLivePreviewProps } from '../Types/live-preview.types.ts'
import type { ViewerTools } from '../../PdfViewer/Types/viewer.types.ts'
import { ViewerShell } from '../../PdfViewer/Components/ViewerShell.tsx'
import { viewerText } from '../../PdfViewer/viewer-text.ts'

// The basic preview does without them, so they come when they are used.
const tools: ViewerTools = {
    Toolbar: onDemand(
        async () =>
            (await import('../../PdfViewer/Components/ViewerToolbar.tsx'))
                .ViewerToolbar,
    ),
    SearchBar: onDemand(
        async () =>
            (await import('../../PdfViewer/Components/ViewerSearchBar.tsx'))
                .ViewerSearchBar,
    ),
    Sidebar: onDemand(
        async () =>
            (await import('../../PdfViewer/Components/ViewerSidebar.tsx'))
                .ViewerSidebar,
    ),
}

/** The PDF of an engine whose draw list this browser cannot show. */
function PdfFrame({
    pdf,
    title,
    className,
    style,
    fallback,
}: Pick<
    PdfLivePreviewProps<unknown>,
    'title' | 'className' | 'style' | 'fallback'
> & { readonly pdf: Blob }): ReactNode {
    const { url } = usePdfFrame(pdf).state
    // A fresh frame per file keeps the history of the page empty.
    return url === undefined ? (
        fallback
    ) : (
        <iframe
            key={url}
            src={url}
            title={title}
            className={className}
            style={style}
        />
    )
}

export function LivePreview<Input>(
    props: PdfLivePreviewProps<Input>,
): ReactNode {
    const {
        input: _input,
        render: _render,
        assetBaseUrl: _assetBaseUrl,
        onElementClick: _onElementClick,
        fallback,
        error,
        toolbar = false,
        sidebar = false,
        ...viewer
    } = props
    const { state, handler } = useLivePreview(props)
    const { language } = usePdfViewerAppearance(props)
    const title =
        props.title ?? viewerText(language)('previewTitle', 'PDF preview')
    if (state.pdf !== undefined)
        return (
            <PdfFrame
                pdf={state.pdf}
                title={title}
                className={viewer.className}
                style={viewer.style}
                fallback={fallback}
            />
        )
    if (state.document === undefined)
        return placeholder({ fallback, error }, state.failure)
    return (
        <ElementContext value={handler.handleElement}>
            <ViewerShell
                {...viewer}
                title={title}
                toolbar={toolbar}
                sidebar={sidebar}
                initialView={false}
                document={state.document}
                tools={tools}
                Overlay={PageElements}
                onError={handler.handleError}
            />
        </ElementContext>
    )
}
