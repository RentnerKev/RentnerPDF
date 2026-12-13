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

export interface PdfViewerProps {
    /** Keep this value stable while the document remains unchanged. */
    readonly source: PdfSource
    /** Optional override for deployments that serve the worker and WASM separately. */
    readonly assetBaseUrl?: string | URL
    /** Defaults to fitting the first page's width up to 100%. Supports 25% through 400%. */
    readonly initialScale?: number
    /** Accessible name of the viewer. Defaults to "PDF viewer". */
    readonly title?: string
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

export interface PdfViewerPageProps {
    readonly document: PdfViewerDocument
    readonly page: ViewerPagePlacement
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
        readonly handleError: (error: unknown) => void
    }
    readonly refs: {
        readonly viewport: RefObject<HTMLDivElement | null>
    }
}
