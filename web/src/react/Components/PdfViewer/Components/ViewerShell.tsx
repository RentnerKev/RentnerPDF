/** @jsxImportSource react */
import { type CSSProperties, type ReactElement } from 'react'
import { viewerCss } from '../viewer-styles.ts'
import { usePdfViewerLogic } from '../Hooks/usePdfViewerLogic.ts'
import { emptyAnnotations } from '../Hooks/useViewerAnnotations.ts'
import { emptyMatches } from '../Hooks/useViewerSearch.ts'
import type { ViewerShellProps } from '../Types/viewer.types.ts'
import { PdfViewerPage } from './PdfViewerPage.tsx'
import { ViewerOpening } from './ViewerOpening.tsx'

const styles = {
    container: { display: 'flex', flexDirection: 'column', minWidth: 0 },
    body: { display: 'flex', flex: '1 1 0%', minWidth: 0, minHeight: 0 },
    // The invoice of an XML source scrolls above its actions.
    source: {
        display: 'flex',
        flexDirection: 'column',
        flex: '1 1 0%',
        minWidth: 0,
    },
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

/** The viewer's frame, pages and tools around an opened document. */
export function ViewerShell(props: ViewerShellProps): ReactElement {
    const { style } = props
    const { state, handler, refs } = usePdfViewerLogic(props)
    const { document, pageCount, part, unstyled, xmlDocument } = state
    const { text } = part
    const { annotations } = state
    const { Toolbar, SearchBar, Sidebar, Export, Invoice } = props.tools
    const annotationTools = props.tools.annotations
    const hasToolbar = Object.values(state.toolbar).some(Boolean)
    return (
        <section
            aria-label={props.title ?? text('title', 'PDF viewer')}
            lang={text.lang}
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
            {hasToolbar && (
                <Toolbar
                    part={part}
                    state={state}
                    handler={handler}
                    icons={props.toolbarIcons}
                    Select={props.toolbarSelect}
                    onError={handler.handleError}
                />
            )}
            {state.toolbar.search && state.search.isOpen && (
                <SearchBar
                    part={part}
                    search={state.search}
                    icons={props.toolbarIcons}
                    onError={handler.handleError}
                />
            )}
            <div {...part('body')} style={styles.body}>
                {document.status === 'ready' &&
                    state.sidebarTab !== undefined && (
                        <Sidebar
                            part={part}
                            tab={state.sidebarTab}
                            isHidden={!state.isSidebarShown}
                            document={document.document}
                            session={document.session}
                            sizes={document.sizes}
                            activePage={state.activePage}
                            rotation={state.rotation}
                            ratio={state.ratio}
                            goToPage={handler.goToPage}
                            onTab={handler.handleSidebarTab}
                            onError={handler.handleError}
                            canExportPages={state.canExportPages}
                            canAnnotate={state.canAnnotate}
                            canReadInvoice={state.canReadInvoice}
                        >
                            {annotationTools &&
                                state.sidebarTab === 'comments' && (
                                    <annotationTools.List
                                        part={part}
                                        icons={props.toolbarIcons}
                                        annotations={annotations}
                                        goToPage={handler.goToPage}
                                    />
                                )}
                            {Export && state.sidebarTab === 'export' && (
                                <Export
                                    part={part}
                                    icons={props.toolbarIcons}
                                    document={document.document}
                                    sizes={document.sizes}
                                    ratio={state.ratio}
                                    activePage={state.activePage}
                                    goToPage={handler.goToPage}
                                    pages={state.exportPages}
                                    arrange={handler.handleArrange}
                                    isBusy={state.filesBusy}
                                    onExport={handler.handleExportPages}
                                />
                            )}
                            {Invoice && state.sidebarTab === 'invoice' && (
                                <Invoice
                                    part={part}
                                    document={document.document}
                                    goToPage={handler.goToPage}
                                    cover={refs.cover}
                                    isHidden={!state.isSidebarShown}
                                    onMarks={annotations.handler.handleMarks}
                                    source={props.source}
                                    fileName={props.fileName}
                                    onError={handler.handleError}
                                    unstyled={unstyled}
                                    nonce={props.nonce}
                                />
                            )}
                        </Sidebar>
                    )}
                {xmlDocument && Invoice && (
                    <div {...part('invoiceSource')} style={styles.source}>
                        <Invoice
                            part={part}
                            document={xmlDocument}
                            onError={handler.handleError}
                            unstyled={unstyled}
                            nonce={props.nonce}
                            isSource
                        />
                    </div>
                )}
                {/* Stays for the pages of the next PDF. */}
                <div
                    {...part('viewport')}
                    aria-label={text('viewport', 'PDF pages')}
                    role="region"
                    tabIndex={0}
                    hidden={xmlDocument !== undefined}
                    ref={refs.viewport}
                    style={styles.viewport}
                    onScroll={handler.handleScroll}
                >
                    {xmlDocument ? undefined : document.status === 'ready' &&
                      pageCount > 0 ? (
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
                                    session={document.session}
                                    Overlay={props.Overlay}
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
                                    annotationTools={annotationTools}
                                    annotations={
                                        annotations.state.byPage.get(
                                            page.index,
                                        ) ?? emptyAnnotations
                                    }
                                    isPlacing={annotations.state.isPlacing}
                                    annotationHandler={annotations.handler}
                                    onError={handler.handleError}
                                />
                            ))}
                        </div>
                    ) : document.status === 'failed' ? (
                        <div role="alert" {...part('message', 'error')}>
                            {text('openFailed', 'Could not open the PDF.')}
                        </div>
                    ) : document.status === 'opening' ||
                      document.status === 'password' ? (
                        <ViewerOpening part={part} state={document} />
                    ) : (
                        <div role="status" {...part('message', 'loading')}>
                            {text('noPages', 'This PDF contains no pages.')}
                        </div>
                    )}
                </div>
            </div>
        </section>
    )
}
