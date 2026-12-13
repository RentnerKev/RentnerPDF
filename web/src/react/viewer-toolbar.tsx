/** @jsxImportSource react */
import type { ViewerPart } from './viewer-styles.ts'
import type { PdfViewerPart } from './Types/viewer.ts'
import type { ReactElement, ReactNode } from 'react'
import type { PdfViewerLogicResult } from './Types/viewer.ts'

function ViewerButton({
    part,
    action,
    label,
    shortcut,
    expanded,
    disabled,
    onClick,
    compact = false,
    children,
}: {
    readonly part: ViewerPart
    readonly action: PdfViewerPart
    readonly label: string
    readonly shortcut: string
    readonly expanded?: boolean
    readonly disabled: boolean
    readonly onClick: () => void
    readonly compact?: boolean
    readonly children: ReactNode
}): ReactElement {
    return (
        <button
            type="button"
            {...(compact
                ? part('button', 'compactButton', action)
                : part('button', action))}
            disabled={disabled}
            aria-label={label}
            aria-keyshortcuts={shortcut}
            aria-expanded={expanded}
            title={label}
            onClick={onClick}
        >
            {children}
        </button>
    )
}

interface ToolbarProps {
    readonly part: ViewerPart
    readonly state: Pick<
        PdfViewerLogicResult['state'],
        | 'toolbar'
        | 'pageCount'
        | 'pageEntry'
        | 'canGoBack'
        | 'canGoForward'
        | 'zoomLabel'
        | 'canZoomOut'
        | 'canZoomIn'
        | 'search'
        | 'filesBusy'
        | 'canFullscreen'
        | 'isFullscreen'
        | 'sidebarEnabled'
        | 'sidebarTab'
        | 'pageMode'
        | 'theme'
    >
    readonly handler: Pick<
        PdfViewerLogicResult['handler'],
        | 'handlePreviousPage'
        | 'handleNextPage'
        | 'handlePageEntry'
        | 'handlePageCommit'
        | 'handlePageKey'
        | 'handleZoomOut'
        | 'handleZoomIn'
        | 'handleRotate'
        | 'handleDownload'
        | 'handlePrint'
        | 'handleFullscreen'
        | 'handleToggleSidebar'
        | 'handlePageMode'
        | 'handleTheme'
    >
}

export function ViewerToolbar({
    state,
    handler,
    part,
}: ToolbarProps): ReactElement | null {
    const { toolbar, pageCount, search, filesBusy, isFullscreen } = state
    const showSidebarButton = toolbar.sidebar && state.sidebarEnabled
    const hasTools =
        toolbar.search ||
        toolbar.rotate ||
        toolbar.download ||
        toolbar.print ||
        toolbar.fullscreen ||
        toolbar.pageMode ||
        toolbar.theme ||
        showSidebarButton
    if (!toolbar.navigation && !toolbar.zoom && !hasTools) return null

    return (
        <div role="group" aria-label="PDF toolbar" {...part('toolbar')}>
            {toolbar.navigation && (
                <div
                    role="group"
                    aria-label="Page navigation"
                    {...part('group', 'navigation')}
                >
                    <ViewerButton
                        compact
                        part={part}
                        action="previousPageButton"
                        label="Previous page"
                        shortcut="PageUp"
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
                        {...part('input', 'pageInput')}
                        value={state.pageEntry}
                        disabled={pageCount === 0}
                        onChange={handler.handlePageEntry}
                        onBlur={handler.handlePageCommit}
                        onKeyDown={handler.handlePageKey}
                    />
                    <span {...part('pageCount')}>of {pageCount || '–'}</span>
                    <ViewerButton
                        compact
                        part={part}
                        action="nextPageButton"
                        label="Next page"
                        shortcut="PageDown"
                        disabled={!state.canGoForward}
                        onClick={handler.handleNextPage}
                    >
                        ›
                    </ViewerButton>
                </div>
            )}
            {toolbar.zoom && (
                <div role="group" aria-label="Zoom" {...part('group', 'zoom')}>
                    <ViewerButton
                        compact
                        part={part}
                        action="zoomOutButton"
                        label="Zoom out"
                        shortcut="-"
                        disabled={!state.canZoomOut}
                        onClick={handler.handleZoomOut}
                    >
                        −
                    </ViewerButton>
                    <output aria-label="Zoom level" {...part('zoomLevel')}>
                        {state.zoomLabel}
                    </output>
                    <ViewerButton
                        compact
                        part={part}
                        action="zoomInButton"
                        label="Zoom in"
                        shortcut="="
                        disabled={!state.canZoomIn}
                        onClick={handler.handleZoomIn}
                    >
                        +
                    </ViewerButton>
                </div>
            )}
            {hasTools && (
                <div
                    role="group"
                    aria-label="PDF tools"
                    {...part('group', 'tools')}
                >
                    {showSidebarButton && (
                        <ViewerButton
                            part={part}
                            action="sidebarButton"
                            label="Toggle sidebar"
                            shortcut="B"
                            expanded={state.sidebarTab !== undefined}
                            disabled={pageCount === 0}
                            onClick={handler.handleToggleSidebar}
                        >
                            Sidebar
                        </ViewerButton>
                    )}
                    {toolbar.search && (
                        <ViewerButton
                            part={part}
                            action="searchButton"
                            label="Search PDF"
                            shortcut="Control+F Meta+F F3"
                            expanded={search.isOpen}
                            disabled={pageCount === 0}
                            onClick={search.isOpen ? search.close : search.open}
                        >
                            Search
                        </ViewerButton>
                    )}
                    {toolbar.rotate && (
                        <ViewerButton
                            part={part}
                            action="rotateButton"
                            label="Rotate clockwise"
                            shortcut="R"
                            disabled={pageCount === 0}
                            onClick={handler.handleRotate}
                        >
                            Rotate
                        </ViewerButton>
                    )}
                    {toolbar.download && (
                        <ViewerButton
                            part={part}
                            action="downloadButton"
                            label="Download PDF"
                            shortcut="Control+S Meta+S"
                            disabled={pageCount === 0 || filesBusy}
                            onClick={handler.handleDownload}
                        >
                            Download
                        </ViewerButton>
                    )}
                    {toolbar.print && (
                        <ViewerButton
                            part={part}
                            action="printButton"
                            label="Print PDF"
                            shortcut="Control+P Meta+P"
                            disabled={pageCount === 0 || filesBusy}
                            onClick={handler.handlePrint}
                        >
                            Print
                        </ViewerButton>
                    )}
                    {toolbar.fullscreen && (
                        <ViewerButton
                            part={part}
                            action="fullscreenButton"
                            label={
                                isFullscreen
                                    ? 'Exit fullscreen'
                                    : 'Enter fullscreen'
                            }
                            shortcut="F"
                            disabled={!state.canFullscreen}
                            onClick={handler.handleFullscreen}
                        >
                            {isFullscreen ? 'Exit fullscreen' : 'Fullscreen'}
                        </ViewerButton>
                    )}
                    {toolbar.pageMode && (
                        <select
                            aria-label="Page layout"
                            title="Page layout"
                            {...part('input', 'pageModeSelect')}
                            value={state.pageMode}
                            onChange={handler.handlePageMode}
                        >
                            <option value="single">Single page</option>
                            <option value="spread">Two-page spread</option>
                        </select>
                    )}
                    {toolbar.theme && (
                        <select
                            aria-label="Theme"
                            title="Theme"
                            {...part('input', 'themeSelect')}
                            value={state.theme}
                            onChange={handler.handleTheme}
                        >
                            <option value="auto">Auto</option>
                            <option value="light">Light</option>
                            <option value="dark">Dark</option>
                        </select>
                    )}
                </div>
            )}
        </div>
    )
}
