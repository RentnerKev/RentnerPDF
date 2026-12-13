/** @jsxImportSource react */
import { memo, type ReactElement, type ReactNode } from 'react'
import type { PdfViewerLogicResult, PdfViewerPart } from './Types/viewer.ts'
import type { ViewerPart } from './viewer-styles.ts'

type ToolButton = readonly [
    show: boolean,
    action: PdfViewerPart,
    label: string,
    shortcut: string,
    disabled: boolean,
    onClick: () => void,
    text: ReactNode,
    expanded?: boolean,
]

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

export const ViewerToolbar = memo(function ViewerToolbar({
    state,
    handler,
    part,
}: ToolbarProps): ReactElement | null {
    const { toolbar, pageCount, search, filesBusy, isFullscreen } = state
    const empty = pageCount === 0
    const button = (
        action: PdfViewerPart,
        label: string,
        shortcut: string,
        disabled: boolean,
        onClick: () => void,
        text: ReactNode,
        compact = false,
        expanded?: boolean,
    ) => (
        <button
            key={action}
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
            {text}
        </button>
    )
    const toolButtons: readonly ToolButton[] = [
        [
            toolbar.sidebar && state.sidebarEnabled,
            'sidebarButton',
            'Toggle sidebar',
            'B',
            empty,
            handler.handleToggleSidebar,
            'Sidebar',
            state.sidebarTab !== undefined,
        ],
        [
            toolbar.search,
            'searchButton',
            'Search PDF',
            'Control+F Meta+F F3',
            empty,
            search.isOpen ? search.close : search.open,
            'Search',
            search.isOpen,
        ],
        [
            toolbar.rotate,
            'rotateButton',
            'Rotate clockwise',
            'R',
            empty,
            handler.handleRotate,
            'Rotate',
        ],
        [
            toolbar.download,
            'downloadButton',
            'Download PDF',
            'Control+S Meta+S',
            empty || filesBusy,
            handler.handleDownload,
            'Download',
        ],
        [
            toolbar.print,
            'printButton',
            'Print PDF',
            'Control+P Meta+P',
            empty || filesBusy,
            handler.handlePrint,
            'Print',
        ],
        [
            toolbar.fullscreen,
            'fullscreenButton',
            isFullscreen ? 'Exit fullscreen' : 'Enter fullscreen',
            'F',
            !state.canFullscreen,
            handler.handleFullscreen,
            isFullscreen ? 'Exit fullscreen' : 'Fullscreen',
        ],
    ]
    const hasTools =
        toolbar.pageMode || toolbar.theme || toolButtons.some((b) => b[0])
    if (!toolbar.navigation && !toolbar.zoom && !hasTools) return null

    return (
        <div role="group" aria-label="PDF toolbar" {...part('toolbar')}>
            {toolbar.navigation && (
                <div
                    role="group"
                    aria-label="Page navigation"
                    {...part('group', 'navigation')}
                >
                    {button(
                        'previousPageButton',
                        'Previous page',
                        'PageUp',
                        !state.canGoBack,
                        handler.handlePreviousPage,
                        '‹',
                        true,
                    )}
                    <input
                        type="text"
                        form=""
                        inputMode="numeric"
                        autoComplete="off"
                        aria-label="Page number"
                        {...part('input', 'pageInput')}
                        value={state.pageEntry}
                        disabled={empty}
                        onChange={handler.handlePageEntry}
                        onBlur={handler.handlePageCommit}
                        onKeyDown={handler.handlePageKey}
                    />
                    <span {...part('pageCount')}>of {pageCount || '–'}</span>
                    {button(
                        'nextPageButton',
                        'Next page',
                        'PageDown',
                        !state.canGoForward,
                        handler.handleNextPage,
                        '›',
                        true,
                    )}
                </div>
            )}
            {toolbar.zoom && (
                <div role="group" aria-label="Zoom" {...part('group', 'zoom')}>
                    {button(
                        'zoomOutButton',
                        'Zoom out',
                        '-',
                        !state.canZoomOut,
                        handler.handleZoomOut,
                        '−',
                        true,
                    )}
                    <output aria-label="Zoom level" {...part('zoomLevel')}>
                        {state.zoomLabel}
                    </output>
                    {button(
                        'zoomInButton',
                        'Zoom in',
                        '=',
                        !state.canZoomIn,
                        handler.handleZoomIn,
                        '+',
                        true,
                    )}
                </div>
            )}
            {hasTools && (
                <div
                    role="group"
                    aria-label="PDF tools"
                    {...part('group', 'tools')}
                >
                    {toolButtons.map(
                        ([
                            show,
                            action,
                            label,
                            shortcut,
                            disabled,
                            onClick,
                            text,
                            expanded,
                        ]) =>
                            show &&
                            button(
                                action,
                                label,
                                shortcut,
                                disabled,
                                onClick,
                                text,
                                false,
                                expanded,
                            ),
                    )}
                    {toolbar.pageMode && (
                        <select
                            form=""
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
                            form=""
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
})
