/** @jsxImportSource react */
import { useMemo, type CSSProperties, type ReactElement } from 'react'
import { viewerCss, viewerParts } from './viewer-styles.ts'
import { usePdfViewerLogic } from './Hooks/usePdfViewerLogic.ts'
import type { PdfViewerProps } from './Types/viewer.ts'
import { PdfViewerPage } from './pdf-viewer-page.tsx'
import { ViewerSearchBar } from './viewer-search-bar.tsx'
import { ViewerToolbar } from './viewer-toolbar.tsx'

const styles = {
    container: { display: 'flex', flexDirection: 'column', minWidth: 0 },
    fullscreen: {
        width: '100%',
        height: '100%',
        maxWidth: 'none',
        maxHeight: 'none',
        margin: 0,
    },
    viewport: {
        flex: '1 1 0%',
        minHeight: 0,
        minWidth: 0,
        overflow: 'auto',
        overflowAnchor: 'none',
        outlineOffset: -2,
        scrollBehavior: 'auto',
        scrollbarGutter: 'stable',
    },
} satisfies Record<string, CSSProperties>

/**
 * Displays a PDF URL, file, byte buffer or RentnerPDF layout in a canvas viewer.
 *
 * ```tsx
 * import PdfViewer from '@rentnerkev/pdf/viewer'
 *
 * <PdfViewer source="/invoice.pdf" />
 * ```
 */
export function PdfViewer(props: PdfViewerProps): ReactElement {
    const { title = 'PDF viewer', className, style } = props
    const part = useMemo(
        () => viewerParts(props.classNames, className),
        [props.classNames, className],
    )
    const { state, handler, refs } = usePdfViewerLogic(props)
    const { document, pageCount } = state
    return (
        <section
            aria-label={title}
            {...part('root')}
            data-rentnerpdf-viewer={props.unstyled ? 'unstyled' : 'styled'}
            ref={refs.viewer}
            onKeyDown={handler.handleKeyboard}
            style={{
                ...styles.container,
                ...style,
                ...(state.isFullscreen ? styles.fullscreen : undefined),
            }}
        >
            {!props.unstyled && <style nonce={props.nonce}>{viewerCss}</style>}
            <ViewerToolbar part={part} state={state} handler={handler} />
            {state.toolbar.search && state.search.isOpen && (
                <ViewerSearchBar part={part} search={state.search} />
            )}
            <div
                {...part('viewport')}
                aria-label="PDF pages"
                role="region"
                tabIndex={0}
                ref={refs.viewport}
                style={styles.viewport}
                onScroll={handler.handleScroll}
            >
                {document.status === 'ready' && pageCount > 0 ? (
                    <div
                        {...part('pages')}
                        style={{
                            position: 'relative',
                            width: state.contentWidth,
                            minWidth: '100%',
                            height: state.contentHeight,
                        }}
                    >
                        {state.pages.map((page) => (
                            <PdfViewerPage
                                key={page.index}
                                part={part}
                                page={page}
                                document={document.document}
                                rotation={state.rotation}
                                goToPage={handler.goToPage}
                                search={state.search}
                                onError={handler.handleError}
                            />
                        ))}
                    </div>
                ) : document.status === 'failed' ? (
                    <div role="alert" {...part('message', 'error')}>
                        Could not open the PDF.
                    </div>
                ) : (
                    <div role="status" {...part('message', 'loading')}>
                        {document.status === 'opening'
                            ? 'Opening PDF…'
                            : 'This PDF contains no pages.'}
                    </div>
                )}
            </div>
        </section>
    )
}
