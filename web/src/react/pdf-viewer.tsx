/** @jsxImportSource react */
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { usePdfViewerLogic } from './Hooks/usePdfViewerLogic.ts'
import type { PdfViewerProps } from './Types/viewer.ts'
import { PdfViewerPage } from './pdf-viewer-page.tsx'

const styles = {
    container: {
        display: 'flex',
        flexDirection: 'column',
        height: 'min(70vh, 640px)',
        minHeight: 160,
        minWidth: 0,
        overflow: 'hidden',
        border: '1px solid #cbd5e1',
        borderRadius: 8,
        color: '#1e293b',
        background: '#e8edf4',
        fontFamily: 'system-ui, sans-serif',
        fontSize: 14,
        boxSizing: 'border-box',
    },
    toolbar: {
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        justifyContent: 'center',
        gap: '6px 20px',
        padding: '7px 10px',
        borderBottom: '1px solid #cbd5e1',
        background: '#f8fafc',
        flexShrink: 0,
    },
    group: {
        display: 'flex',
        gap: 5,
        alignItems: 'center',
        fontVariantNumeric: 'tabular-nums',
    },
    control: {
        boxSizing: 'border-box',
        height: 32,
        borderRadius: 5,
        border: '1px solid #cbd5e1',
        color: '#1e293b',
        background: '#fff',
        font: 'inherit',
        outlineOffset: 2,
    },
    message: {
        minHeight: '100%',
        display: 'grid',
        placeItems: 'center',
        padding: 16,
        boxSizing: 'border-box',
        textAlign: 'center',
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

function ViewerButton({
    label,
    disabled,
    onClick,
    children,
}: {
    readonly label: string
    readonly disabled: boolean
    readonly onClick: () => void
    readonly children: ReactNode
}): ReactElement {
    return (
        <button
            type="button"
            style={{
                ...styles.control,
                width: 32,
                fontSize: 19,
                lineHeight: 1,
                cursor: disabled ? 'default' : 'pointer',
                opacity: disabled ? 0.52 : 1,
            }}
            disabled={disabled}
            aria-label={label}
            onClick={onClick}
        >
            {children}
        </button>
    )
}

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
    const { state, handler, refs } = usePdfViewerLogic(props)
    const { document, pageCount } = state
    return (
        <section
            aria-label={title}
            className={className}
            style={{ ...styles.container, ...style }}
        >
            <div style={styles.toolbar}>
                <div
                    role="group"
                    aria-label="Page navigation"
                    style={styles.group}
                >
                    <ViewerButton
                        label="Previous page"
                        disabled={!state.canGoBack}
                        onClick={handler.handlePreviousPage}
                    >
                        ‹
                    </ViewerButton>
                    <input
                        type="text"
                        inputMode="numeric"
                        autoComplete="off"
                        aria-label="Page number"
                        style={{
                            ...styles.control,
                            width: 46,
                            padding: '0 3px',
                            textAlign: 'center',
                        }}
                        value={state.pageEntry}
                        disabled={pageCount === 0}
                        onChange={handler.handlePageEntry}
                        onBlur={handler.handlePageCommit}
                        onKeyDown={handler.handlePageKey}
                    />
                    <span style={{ whiteSpace: 'nowrap' }}>
                        of {pageCount || '–'}
                    </span>
                    <ViewerButton
                        label="Next page"
                        disabled={!state.canGoForward}
                        onClick={handler.handleNextPage}
                    >
                        ›
                    </ViewerButton>
                </div>
                <div role="group" aria-label="Zoom" style={styles.group}>
                    <ViewerButton
                        label="Zoom out"
                        disabled={!state.canZoomOut}
                        onClick={handler.handleZoomOut}
                    >
                        −
                    </ViewerButton>
                    <output
                        aria-label="Zoom level"
                        style={{ minWidth: 46, textAlign: 'center' }}
                    >
                        {state.zoomLabel}
                    </output>
                    <ViewerButton
                        label="Zoom in"
                        disabled={!state.canZoomIn}
                        onClick={handler.handleZoomIn}
                    >
                        +
                    </ViewerButton>
                </div>
            </div>
            <div
                aria-label="PDF pages"
                role="region"
                tabIndex={0}
                ref={refs.viewport}
                style={styles.viewport}
                onScroll={handler.handleScroll}
            >
                {document.status === 'ready' && pageCount > 0 ? (
                    <div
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
                                page={page}
                                document={document.document}
                                onError={handler.handleError}
                            />
                        ))}
                    </div>
                ) : document.status === 'failed' ? (
                    <div role="alert" style={styles.message}>
                        Could not open the PDF.
                    </div>
                ) : (
                    <div role="status" style={styles.message}>
                        {document.status === 'opening'
                            ? 'Opening PDF…'
                            : 'This PDF contains no pages.'}
                    </div>
                )}
            </div>
        </section>
    )
}
