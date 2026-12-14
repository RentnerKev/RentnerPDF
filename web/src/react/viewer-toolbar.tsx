/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import type {
    PdfViewerLogicResult,
    PdfViewerProps,
    PdfViewerToolbarIcons,
    PdfViewerToolbarSelectProps,
} from './Types/viewer.ts'
import type { ViewerPart } from './viewer-styles.ts'
import { targetValue } from './viewer-commands.ts'
import { viewerButtons, withTooltip } from './viewer-tooltip.tsx'

const pageModes = [
    { value: 'single', label: 'Single page' },
    { value: 'spread', label: 'Two-page spread' },
] as const

const themes = [
    { value: 'auto', label: 'Auto' },
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
] as const

interface ToolbarProps {
    readonly part: ViewerPart
    readonly icons?: PdfViewerToolbarIcons
    readonly Select?: PdfViewerProps['toolbarSelect']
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
    icons,
    Select,
}: ToolbarProps): ReactElement | null {
    const { toolbar, pageCount, search, filesBusy, isFullscreen } = state
    const empty = pageCount === 0
    const button = viewerButtons(
        part,
        isFullscreen
            ? { ...icons, fullscreenButton: icons?.exitFullscreenButton }
            : icons,
    )
    const select = (props: PdfViewerToolbarSelectProps) =>
        Select ? (
            <Select {...props} />
        ) : (
            withTooltip(
                part,
                <select
                    form=""
                    aria-label={props.label}
                    {...part('input', props.part)}
                    value={props.value}
                    onChange={(event) =>
                        props.onValueChange(targetValue(event))
                    }
                >
                    {props.options.map(({ value, label }) => (
                        <option key={value} value={value}>
                            {label}
                        </option>
                    ))}
                </select>,
            )
        )
    const toolButtons = [
        toolbar.sidebar &&
            state.sidebarEnabled &&
            button(
                'sidebarButton',
                'Toggle sidebar',
                'B',
                empty,
                handler.handleToggleSidebar,
                'Sidebar',
                false,
                state.sidebarTab !== undefined,
            ),
        toolbar.search &&
            button(
                'searchButton',
                'Search PDF',
                'Control+F Meta+F F3',
                empty,
                search.isOpen ? search.close : search.open,
                'Search',
                false,
                search.isOpen,
            ),
        toolbar.rotate &&
            button(
                'rotateButton',
                'Rotate clockwise',
                'R',
                empty,
                handler.handleRotate,
                'Rotate',
            ),
        toolbar.download &&
            button(
                'downloadButton',
                'Download PDF',
                'Control+S Meta+S',
                empty || filesBusy,
                handler.handleDownload,
                'Download',
            ),
        toolbar.print &&
            button(
                'printButton',
                'Print PDF',
                'Control+P Meta+P',
                empty || filesBusy,
                handler.handlePrint,
                'Print',
            ),
        toolbar.fullscreen &&
            button(
                'fullscreenButton',
                isFullscreen ? 'Exit fullscreen' : 'Enter fullscreen',
                'F',
                !state.canFullscreen,
                handler.handleFullscreen,
                isFullscreen ? 'Exit fullscreen' : 'Fullscreen',
            ),
    ]
    const hasTools =
        toolbar.pageMode || toolbar.theme || toolButtons.some(Boolean)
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
                    {toolButtons}
                    {toolbar.pageMode &&
                        select({
                            part: 'pageModeSelect',
                            label: 'Page layout',
                            options: pageModes,
                            value: state.pageMode,
                            onValueChange: handler.handlePageMode,
                        })}
                    {toolbar.theme &&
                        select({
                            part: 'themeSelect',
                            label: 'Theme',
                            options: themes,
                            value: state.theme,
                            onValueChange: handler.handleTheme,
                        })}
                </div>
            )}
        </div>
    )
})
