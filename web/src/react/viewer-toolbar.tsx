/** @jsxImportSource react */
import { memo, useMemo, type ReactElement } from 'react'
import type {
    PdfViewerToolbarSelectProps,
    ViewerToolbarProps,
} from './Types/viewer.ts'
import { targetValue } from './viewer-commands.ts'
import { viewerButtons, withTooltip } from './viewer-tooltip.tsx'

export const ViewerToolbar = memo(function ViewerToolbar({
    state,
    handler,
    part,
    icons,
    Select,
}: ViewerToolbarProps): ReactElement | null {
    const { toolbar, pageCount, search, filesBusy, isFullscreen } = state
    const { text } = part
    const empty = pageCount === 0
    // An application's select gets the same options until they change.
    const [pageModes, themes] = useMemo(
        () => [
            [
                { value: 'single', label: text('singlePage', 'Single page') },
                {
                    value: 'spread',
                    label: text('pageSpread', 'Two-page spread'),
                },
            ],
            [
                { value: 'auto', label: text('themeAuto', 'Auto') },
                { value: 'light', label: text('themeLight', 'Light') },
                { value: 'dark', label: text('themeDark', 'Dark') },
            ],
        ],
        [text],
    )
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
                false,
                undefined,
                isFullscreen ? 'exitFullscreenButton' : 'fullscreenButton',
            ),
    ]
    const hasTools =
        toolbar.pageMode || toolbar.theme || toolButtons.some(Boolean)
    if (!toolbar.navigation && !toolbar.zoom && !hasTools) return null

    return (
        <div
            role="group"
            aria-label={text('toolbar', 'PDF toolbar')}
            {...part('toolbar')}
        >
            {toolbar.navigation && (
                <div
                    role="group"
                    aria-label={text('navigation', 'Page navigation')}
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
                        aria-label={text('pageInput', 'Page number')}
                        {...part('input', 'pageInput')}
                        value={state.pageEntry}
                        disabled={empty}
                        onChange={handler.handlePageEntry}
                        onBlur={handler.handlePageCommit}
                        onKeyDown={handler.handlePageKey}
                    />
                    <span {...part('pageCount')}>
                        {text('pageCount', `of ${pageCount || '–'}`, pageCount)}
                    </span>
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
                <div
                    role="group"
                    aria-label={text('zoom', 'Zoom')}
                    {...part('group', 'zoom')}
                >
                    {button(
                        'zoomOutButton',
                        'Zoom out',
                        '-',
                        !state.canZoomOut,
                        handler.handleZoomOut,
                        '−',
                        true,
                    )}
                    <output
                        aria-label={text('zoomLevel', 'Zoom level')}
                        {...part('zoomLevel')}
                    >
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
                    aria-label={text('tools', 'PDF tools')}
                    {...part('group', 'tools')}
                >
                    {toolButtons}
                    {toolbar.pageMode &&
                        select({
                            part: 'pageModeSelect',
                            label: text('pageModeSelect', 'Page layout'),
                            options: pageModes,
                            value: state.pageMode,
                            onValueChange: handler.handlePageMode,
                        })}
                    {toolbar.theme &&
                        select({
                            part: 'themeSelect',
                            label: text('themeSelect', 'Theme'),
                            options: themes,
                            value: state.theme,
                            onValueChange: handler.handleTheme,
                        })}
                </div>
            )}
        </div>
    )
})
