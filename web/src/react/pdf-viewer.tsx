/** @jsxImportSource react */
import type { CSSProperties, ReactElement } from 'react'
import { viewerCss } from './viewer-styles.ts'
import { usePdfViewerLogic } from './Hooks/usePdfViewerLogic.ts'
import { emptyMatches } from './Hooks/useViewerSearch.ts'
import type { PdfViewerProps } from './Types/viewer.ts'
import { PdfViewerPage } from './pdf-viewer-page.tsx'
import { ViewerOpening } from './viewer-opening.tsx'
import { ViewerSearchBar } from './viewer-search-bar.tsx'
import { ViewerSidebar } from './viewer-sidebar.tsx'
import { ViewerToolbar } from './viewer-toolbar.tsx'

const styles = {
    container: { display: 'flex', flexDirection: 'column', minWidth: 0 },
    body: { display: 'flex', flex: '1 1 0%', minWidth: 0, minHeight: 0 },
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
    const { title = 'PDF viewer', style } = props
    const { state, handler, refs } = usePdfViewerLogic(props)
    const { document, pageCount, part, unstyled } = state
    return (
        <section
            aria-label={title}
            {...part('root')}
            data-rentnerpdf-viewer={unstyled ? 'unstyled' : 'styled'}
            data-pdf-theme={state.theme}
            data-pdf-page-mode={state.pageMode}
            ref={refs.viewer}
            onKeyDown={handler.handleKeyboard}
            style={{
                ...styles.container,
                ...style,
                ...(state.isFullscreen ? styles.fullscreen : undefined),
            }}
        >
            {!unstyled && <style nonce={props.nonce}>{viewerCss}</style>}
            <ViewerToolbar
                part={part}
                state={state}
                handler={handler}
                icons={props.toolbarIcons}
                Select={props.toolbarSelect}
            />
            {state.toolbar.search && state.search.isOpen && (
                <ViewerSearchBar
                    part={part}
                    search={state.search}
                    icons={props.toolbarIcons}
                />
            )}
            <div {...part('body')} style={styles.body}>
                {document.status === 'ready' &&
                    state.sidebarTab !== undefined && (
                        <ViewerSidebar
                            part={part}
                            tab={state.sidebarTab}
                            document={document.document}
                            sizes={document.sizes}
                            activePage={state.activePage}
                            rotation={state.rotation}
                            ratio={state.ratio}
                            goToPage={handler.goToPage}
                            onTab={handler.handleSidebarTab}
                            onError={handler.handleError}
                        />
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
                                    matches={
                                        state.search.matchesByPage.get(
                                            page.index,
                                        ) ?? emptyMatches
                                    }
                                    activeMatch={
                                        state.search.active?.page === page.index
                                            ? state.search.active
                                            : undefined
                                    }
                                    formValues={state.forms.values}
                                    onFormChange={state.forms.change}
                                    onError={handler.handleError}
                                />
                            ))}
                        </div>
                    ) : document.status === 'failed' ? (
                        <div role="alert" {...part('message', 'error')}>
                            Could not open the PDF.
                        </div>
                    ) : document.status === 'opening' ||
                      document.status === 'password' ? (
                        <ViewerOpening part={part} state={document} />
                    ) : (
                        <div role="status" {...part('message', 'loading')}>
                            This PDF contains no pages.
                        </div>
                    )}
                </div>
            </div>
        </section>
    )
}
