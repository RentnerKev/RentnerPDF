import type {
    ChangeEvent,
    CSSProperties,
    KeyboardEvent,
    RefObject,
} from 'react'
import type {
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
} from '../../viewer/core.ts'
import type { ViewerPart } from '../viewer-styles.ts'
import type { ViewerSearch } from '../Hooks/useViewerSearch.ts'

/** Toolbar groups and their shortcuts. Omitted groups are enabled. */
export interface PdfViewerToolbarOptions {
    readonly navigation?: boolean
    readonly zoom?: boolean
    readonly search?: boolean
    readonly rotate?: boolean
    readonly download?: boolean
    readonly print?: boolean
    readonly fullscreen?: boolean
}

/** Class names for individual viewer elements. Shared and specific classes compose. */
export type PdfViewerPart =
    | 'root'
    | 'toolbar'
    | 'group'
    | 'navigation'
    | 'zoom'
    | 'tools'
    | 'button'
    | 'compactButton'
    | 'input'
    | 'pageInput'
    | 'pageCount'
    | 'zoomLevel'
    | 'previousPageButton'
    | 'nextPageButton'
    | 'zoomInButton'
    | 'zoomOutButton'
    | 'searchButton'
    | 'rotateButton'
    | 'downloadButton'
    | 'printButton'
    | 'fullscreenButton'
    | 'searchBar'
    | 'searchInput'
    | 'searchStatus'
    | 'searchActions'
    | 'previousMatchButton'
    | 'nextMatchButton'
    | 'closeSearchButton'
    | 'viewport'
    | 'pages'
    | 'page'
    | 'canvas'
    | 'textLayer'
    | 'textRun'
    | 'link'
    | 'highlight'
    | 'activeHighlight'
    | 'message'
    | 'pageMessage'
    | 'loading'
    | 'error'

export type PdfViewerClassNames = Readonly<
    Partial<Record<PdfViewerPart, string>>
>

export interface PdfViewerProps {
    /** Keep this value stable while the document remains unchanged. */
    readonly source: PdfSource
    /** Optional override for deployments that serve the worker and WASM separately. */
    readonly assetBaseUrl?: string | URL
    /** Defaults to fitting the first page's width up to 100%. Supports 25% through 400%. */
    readonly initialScale?: number
    /** Accessible name of the viewer. Defaults to "PDF viewer". */
    readonly title?: string
    /** Set to false to hide the toolbar and disable its shortcuts. Defaults to true. */
    readonly toolbar?: boolean | PdfViewerToolbarOptions
    /** Optional name to suggest when downloading the PDF. */
    readonly fileName?: string
    /** Tailwind or CSS classes, composed with the outer className. */
    readonly classNames?: PdfViewerClassNames
    /** Omit the built-in visual styles. Supply a height on the root. */
    readonly unstyled?: boolean
    /** Content Security Policy nonce for the built-in stylesheet. */
    readonly nonce?: string
    readonly className?: string
    readonly style?: CSSProperties
    /** The underlying error from opening the document or painting a page. */
    readonly onError?: (error: unknown) => void
}

export interface ViewerPageLayout {
    readonly index: number
    readonly top: number
    readonly width: number
    readonly height: number
}

export interface ViewerPagePlacement extends ViewerPageLayout {
    readonly renderScale: number
}

export interface ViewerLayout {
    readonly pages: readonly ViewerPageLayout[]
    readonly height: number
    readonly width: number
}

export type ViewerRotation = 0 | 90 | 180 | 270
export type ViewerPageNavigation = (
    index: number,
    top?: number,
    left?: number,
) => void

export interface PdfViewerPageProps {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly page: ViewerPagePlacement
    readonly rotation: number
    readonly goToPage: ViewerPageNavigation
    readonly search: ViewerSearch
    readonly onError: (error: unknown) => void
}

export type ViewerDocumentState =
    | { readonly status: 'opening' | 'failed' }
    | {
          readonly status: 'ready'
          readonly document: PdfViewerDocument
          readonly sizes: readonly PdfPageSize[]
      }

export interface PdfViewerLogicResult {
    readonly state: {
        readonly document: ViewerDocumentState
        readonly pages: readonly ViewerPagePlacement[]
        readonly contentWidth: number
        readonly contentHeight: number
        readonly pageEntry: string
        readonly pageCount: number
        readonly canGoBack: boolean
        readonly canGoForward: boolean
        readonly zoomLabel: string
        readonly canZoomOut: boolean
        readonly canZoomIn: boolean
        readonly rotation: ViewerRotation
        readonly search: ViewerSearch
        readonly toolbar: Required<PdfViewerToolbarOptions>
        readonly filesBusy: boolean
        readonly canFullscreen: boolean
        readonly isFullscreen: boolean
    }
    readonly handler: {
        readonly handleScroll: () => void
        readonly handlePreviousPage: () => void
        readonly handleNextPage: () => void
        readonly handlePageEntry: (event: ChangeEvent<HTMLInputElement>) => void
        readonly handlePageCommit: () => void
        readonly handlePageKey: (event: KeyboardEvent<HTMLInputElement>) => void
        readonly handleZoomOut: () => void
        readonly handleZoomIn: () => void
        readonly handleRotate: () => void
        readonly handleDownload: () => void
        readonly handlePrint: () => void
        readonly handleFullscreen: () => void
        readonly handleKeyboard: (event: KeyboardEvent<HTMLElement>) => void
        readonly goToPage: ViewerPageNavigation
        readonly handleError: (error: unknown) => void
    }
    readonly refs: {
        readonly viewport: RefObject<HTMLDivElement | null>
        readonly viewer: RefObject<HTMLElement | null>
    }
}
