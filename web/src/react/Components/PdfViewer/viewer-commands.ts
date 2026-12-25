import type {
    PdfViewerProps,
    PdfViewerToolbarOptions,
} from './Types/viewer.types.ts'

// The package also typechecks without the DOM library.
export function targetValue(event: { currentTarget: unknown }) {
    return (event.currentTarget as { readonly value: string }).value
}

export type ViewerCommand =
    | 'previousPage'
    | 'nextPage'
    | 'firstPage'
    | 'lastPage'
    | 'zoomIn'
    | 'zoomOut'
    | 'rotate'
    | 'download'
    | 'print'
    | 'fullscreen'
    | 'sidebar'
    | 'search'
    | 'nextMatch'
    | 'previousMatch'
    | 'closeSearch'
    | 'highlight'
    | 'comment'

export function isComposing(event: { readonly nativeEvent: unknown }): boolean {
    return (
        (event.nativeEvent as { readonly isComposing?: boolean })
            .isComposing === true
    )
}

interface Shortcut {
    readonly key: string
    readonly altKey: boolean
    readonly ctrlKey: boolean
    readonly metaKey: boolean
    readonly shiftKey: boolean
}

export function viewerToolbarOptions(
    toolbar: PdfViewerProps['toolbar'],
): Required<PdfViewerToolbarOptions> {
    const options = typeof toolbar === 'object' ? toolbar : undefined
    const enabled = toolbar !== false
    return {
        navigation: options?.navigation ?? enabled,
        zoom: options?.zoom ?? enabled,
        search: options?.search ?? enabled,
        rotate: options?.rotate ?? enabled,
        download: options?.download ?? enabled,
        exportPages: options?.exportPages ?? options?.download ?? enabled,
        annotations: options?.annotations ?? options?.download ?? enabled,
        invoice: options?.invoice ?? false,
        print: options?.print ?? enabled,
        fullscreen: options?.fullscreen ?? enabled,
        sidebar: options?.sidebar ?? enabled,
        pageMode: options?.pageMode ?? enabled,
        theme: options?.theme ?? enabled,
    }
}

/** An XML source has no pages: only fullscreen and the theme apply. */
export function xmlToolbarOptions({
    fullscreen,
    theme,
}: Required<PdfViewerToolbarOptions>): Required<PdfViewerToolbarOptions> {
    return {
        ...viewerToolbarOptions(false),
        fullscreen,
        theme,
    }
}

export function viewerCommand(
    shortcut: Shortcut,
    tools: Required<PdfViewerToolbarOptions>,
    editing: boolean,
    searchOpen: boolean,
): ViewerCommand | undefined {
    if (shortcut.altKey) return undefined
    const key = shortcut.key.toLowerCase()
    if (shortcut.ctrlKey || shortcut.metaKey) {
        if (shortcut.shiftKey) return undefined
        if (key === 'f' && tools.search) return 'search'
        if (key === 'p' && tools.print) return 'print'
        if (key === 's' && tools.download) return 'download'
        return undefined
    }
    if (tools.search && key === 'escape' && searchOpen) return 'closeSearch'
    if (tools.search && key === 'f3') {
        if (!searchOpen) return 'search'
        return shortcut.shiftKey ? 'previousMatch' : 'nextMatch'
    }
    if (editing) return undefined
    if (tools.navigation && !shortcut.shiftKey) {
        if (key === 'pageup') return 'previousPage'
        if (key === 'pagedown') return 'nextPage'
        if (key === 'home') return 'firstPage'
        if (key === 'end') return 'lastPage'
    }
    if (tools.zoom) {
        if (key === '+' || key === '=') return 'zoomIn'
        if (key === '-') return 'zoomOut'
    }
    if (key === 'r' && tools.rotate) return 'rotate'
    if (key === 'f' && tools.fullscreen) return 'fullscreen'
    if (key === 'b' && tools.sidebar) return 'sidebar'
    if (key === 'h' && tools.annotations) return 'highlight'
    if (key === 'c' && tools.annotations) return 'comment'
    return undefined
}
