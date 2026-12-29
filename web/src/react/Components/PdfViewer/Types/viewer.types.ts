import type {
    AriaAttributes,
    ChangeEvent,
    ComponentType,
    CSSProperties,
    KeyboardEvent,
    ReactElement,
    ReactNode,
    RefObject,
} from 'react'
import type {
    PdfAnnotation,
    PdfFileOptions,
    PdfFormField,
    PdfFormValues,
    PdfHighlight,
    PdfInvoiceFile,
    PdfPageContent,
    PdfPageSize,
    PdfSource,
    PdfViewerDocument,
    PdfViewerProgress,
} from '../../../../viewer/core.ts'
import type { PageRotation } from '../../../../engine/Types/page-export.types.ts'
import type { XmlInvoiceReading } from '../../../../invoice/Types/xml-invoice.types.ts'
import type {
    ViewerInvoiceDocument,
    ViewerXmlFile,
} from '../../../../viewer/Types/document.types.ts'
import type { ViewerPart } from '../viewer-styles.ts'
import type {
    ViewerAnnotation,
    ViewerAnnotations,
} from './viewer-annotations.types.ts'
import type { PdfSearchMatch, ViewerSearch } from './viewer-search.types.ts'
import type {
    PdfViewerLanguage,
    ViewerMessage,
} from './viewer-language.types.ts'

export type PdfViewerTheme = 'auto' | 'light' | 'dark'
export type PdfViewerPageMode = 'single' | 'spread'
/** What of the first pages fits the window while no zoom is chosen. */
export type ViewerFit = 'page' | 'page-width'
export type PdfViewerSidebarTab =
    'thumbnails' | 'outline' | 'comments' | 'export' | 'invoice'

/** Toolbar groups and their shortcuts. Omitted ones are on, except `invoice`. */
export interface PdfViewerToolbarOptions {
    readonly navigation?: boolean
    readonly zoom?: boolean
    readonly search?: boolean
    readonly rotate?: boolean
    readonly download?: boolean
    /**
     * The sidebar tab that exports selected pages as a new PDF. Follows
     * `download` unless set.
     */
    readonly exportPages?: boolean
    /**
     * The sidebar tab that highlights text and adds comments for the
     * downloaded PDF. Follows `download` unless set.
     */
    readonly annotations?: boolean
    /**
     * The sidebar tab with the data of an embedded Factur-X, ZUGFeRD or
     * XRechnung invoice, its comparison with the pages and its validation.
     * Off unless set here or opened with `sidebar="invoice"`.
     */
    readonly invoice?: boolean
    readonly print?: boolean
    readonly fullscreen?: boolean
    readonly sidebar?: boolean
    readonly pageMode?: boolean
    readonly theme?: boolean
}

/** Replaces button contents only. The viewer owns labels and shortcuts. */
export interface PdfViewerToolbarIcons {
    readonly previousPageButton?: ReactNode
    readonly nextPageButton?: ReactNode
    readonly zoomOutButton?: ReactNode
    readonly zoomInButton?: ReactNode
    readonly sidebarButton?: ReactNode
    readonly searchButton?: ReactNode
    readonly rotateButton?: ReactNode
    readonly downloadButton?: ReactNode
    readonly printButton?: ReactNode
    readonly fullscreenButton?: ReactNode
    readonly exitFullscreenButton?: ReactNode
    readonly previousMatchButton?: ReactNode
    readonly nextMatchButton?: ReactNode
    readonly closeSearchButton?: ReactNode
    readonly selectPagesButton?: ReactNode
    readonly movePagesUpButton?: ReactNode
    readonly movePagesDownButton?: ReactNode
    readonly rotatePagesButton?: ReactNode
    readonly moveFileUpButton?: ReactNode
    readonly moveFileDownButton?: ReactNode
    readonly removeFileButton?: ReactNode
    readonly highlightButton?: ReactNode
    readonly commentButton?: ReactNode
    readonly removeAnnotationButton?: ReactNode
}

/** Wrap the supplied control or link without replacing its accessible name. */
export interface PdfViewerTooltipProps {
    readonly children: ReactElement<AriaAttributes>
    readonly label: string
    readonly shortcut?: string
    readonly disabled?: boolean
}

/** Controlled selector for the viewer toolbar. Keep its popup inside the fullscreen viewer. */
export interface PdfViewerToolbarSelectProps {
    readonly part: 'pageModeSelect' | 'themeSelect'
    readonly label: string
    readonly options: readonly {
        readonly value: string
        readonly label: string
    }[]
    readonly value: string
    readonly onValueChange: (value: string) => void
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
    | 'sidebarButton'
    | 'select'
    | 'pageModeSelect'
    | 'themeSelect'
    | 'selectMenu'
    | 'selectOption'
    | 'searchBar'
    | 'searchInput'
    | 'searchStatus'
    | 'searchActions'
    | 'previousMatchButton'
    | 'nextMatchButton'
    | 'closeSearchButton'
    | 'viewport'
    | 'body'
    | 'sidebar'
    | 'sidebarTabs'
    | 'sidebarTab'
    | 'thumbnailList'
    | 'thumbnailTrack'
    | 'thumbnailButton'
    | 'thumbnailCanvas'
    | 'thumbnailNumber'
    | 'outlineList'
    | 'outlineItem'
    | 'outlineDisclosure'
    | 'outlineLink'
    | 'sidebarMessage'
    | 'exportControls'
    | 'selectPagesButton'
    | 'movePagesUpButton'
    | 'movePagesDownButton'
    | 'rotatePagesButton'
    | 'pageList'
    | 'pageOption'
    | 'exportFooter'
    | 'mergeList'
    | 'mergeItem'
    | 'mergeName'
    | 'moveFileUpButton'
    | 'moveFileDownButton'
    | 'removeFileButton'
    | 'addFilesButton'
    | 'exportStatus'
    | 'exportPagesButton'
    | 'annotationControls'
    | 'highlightButton'
    | 'commentButton'
    | 'annotationStatus'
    | 'annotationList'
    | 'annotationItem'
    | 'annotationHeader'
    | 'annotationLink'
    | 'annotationText'
    | 'commentInput'
    | 'removeAnnotationButton'
    | 'invoiceSource'
    | 'invoicePanel'
    | 'invoiceData'
    | 'originalValuesButton'
    | 'invoiceSection'
    | 'invoiceHeading'
    | 'invoiceFields'
    | 'invoiceTable'
    | 'invoiceTotals'
    | 'invoiceAmount'
    | 'invoiceLineButton'
    | 'invoiceLineDetails'
    | 'invoiceNote'
    | 'invoiceComparisonSummary'
    | 'invoiceComparison'
    | 'invoiceComparedField'
    | 'invoiceComparisonStatus'
    | 'invoiceJumpButton'
    | 'invoiceValidationStatus'
    | 'invoiceValidationDetails'
    | 'invoiceUnchecked'
    | 'invoiceFindingGroup'
    | 'invoiceFindings'
    | 'invoiceFinding'
    | 'invoiceFindingRule'
    | 'invoiceFindingPosition'
    | 'invoiceValidationActions'
    | 'invoiceFooter'
    | 'downloadInvoiceButton'
    | 'downloadInvoicePdfButton'
    | 'downloadInvoiceReportButton'
    | 'downloadInvoiceAttachmentButton'
    | 'pages'
    | 'page'
    | 'canvas'
    | 'textLayer'
    | 'textRun'
    | 'link'
    | 'element'
    | 'highlight'
    | 'activeHighlight'
    | 'mark'
    | 'commentMarker'
    | 'commentPlace'
    | 'pageComment'
    | 'message'
    | 'pageMessage'
    | 'loading'
    | 'error'
    | 'progress'
    | 'passwordForm'
    | 'passwordInput'
    | 'passwordButton'
    | 'formField'
    | 'formText'
    | 'formSelect'
    | 'formCheckbox'
    | 'formRadio'

export type PdfViewerClassNames = Readonly<
    Partial<Record<PdfViewerPart, string>>
>

export interface PdfViewerAppearance {
    /** Override individual inherited slots. An empty string clears a slot. */
    readonly classNames?: PdfViewerClassNames
    /** Auto follows the user's system preference and is the default. */
    readonly theme?: PdfViewerTheme
    /** Omit the built-in visual styles. Supply a height on the root. */
    readonly unstyled?: boolean
    /**
     * The language of the texts, numbers and dates, such as `viewerGerman`,
     * or single texts to replace. Defaults to English. Keep this value
     * stable: create your own texts outside of the component.
     */
    readonly language?: PdfViewerLanguage | undefined
}

export interface PdfViewerProviderProps extends PdfViewerAppearance {
    readonly children: ReactNode
}

export interface PdfViewerProps extends PdfViewerAppearance {
    /**
     * Keep this value stable while the document remains unchanged. The
     * viewer also shows the XML of an electronic invoice, such as an
     * XRechnung, which it tells from a PDF by its first bytes.
     */
    readonly source: PdfSource
    /** Optional override for deployments that serve the worker and WASM separately. */
    readonly assetBaseUrl?: string | URL
    /**
     * The zoom to start with, as a factor from 0.25 to 4. Defaults to fitting
     * the first page's width up to 100%; `'page-width'` fits it at any zoom
     * up to 400%. A fitted page follows the width until the reader zooms.
     */
    readonly initialScale?: number | 'page-width'
    /**
     * The page to show, counted from 1. A new value moves the viewer, and a
     * new document opens at this page. Use it with `onPageChange`.
     */
    readonly page?: number
    /**
     * Called with the page at the top of the viewport, counted from 1, when
     * the reader moves to another page. Also called with the page in use when
     * `page` is not in the document.
     */
    readonly onPageChange?: (page: number) => void
    /**
     * The zoom as a factor: 1 is 100%, from 0.25 to 4. The viewer keeps this
     * zoom until the value changes. Use it with `onScaleChange`.
     */
    readonly scale?: number
    /**
     * Called with the zoom factor the reader chooses. Also called with the
     * zoom in use when `scale` is out of bounds.
     */
    readonly onScaleChange?: (scale: number) => void
    /**
     * The text to find. The viewer marks its matches and goes to the first
     * one; an empty string ends the search. Use it with
     * `onSearchQueryChange`.
     */
    readonly searchQuery?: string
    /**
     * Called with the text the reader looks for, and with an empty string
     * when the reader closes the search.
     */
    readonly onSearchQueryChange?: (query: string) => void
    /** Accessible name of the viewer. Defaults to "PDF viewer" in English. */
    readonly title?: string
    /** Set to false to hide the toolbar and disable its shortcuts. Defaults to true. */
    readonly toolbar?: boolean | PdfViewerToolbarOptions
    /** Omitted icons keep the built-in button contents. */
    readonly toolbarIcons?: PdfViewerToolbarIcons
    /**
     * Optional replacement for the page layout and theme selects. Their
     * built-in menu takes `classNames` for `select`, `selectMenu` and
     * `selectOption`.
     */
    readonly toolbarSelect?: ComponentType<PdfViewerToolbarSelectProps>
    /** Optional tooltip for built-in controls and external PDF links. */
    readonly tooltip?: ComponentType<PdfViewerTooltipProps>
    /**
     * Optional name to suggest when downloading the PDF, or the XML of an
     * XML source.
     */
    readonly fileName?: string
    /** The sidebar starts collapsed. Pass a tab to open it or false to hide the toggle. */
    readonly sidebar?: boolean | PdfViewerSidebarTab
    /** Initial continuous page arrangement. Defaults to single pages. */
    readonly initialPageMode?: PdfViewerPageMode
    /**
     * A document can say how it wants to be opened (`initialView` of
     * `<Document>`): with which page, zoom, arrangement and sidebar tab. The
     * viewer follows it where `page`, `scale`, `initialScale`,
     * `initialPageMode` and `sidebar` are not set. False opens every
     * document the same way.
     */
    readonly initialView?: boolean
    /** Initial PDF password. An unlock prompt appears when needed. */
    readonly password?: string
    readonly onProgress?: (progress: PdfViewerProgress) => void
    /** Enable incremental requests for large HTTP PDFs. Defaults to true. */
    readonly rangeRequests?: boolean
    /**
     * Whole font files for edited form text that neither the fonts in the PDF
     * nor the packaged Noto Sans can show, such as Arabic or Devanagari. The
     * printed and downloaded file embeds the glyphs it uses.
     */
    readonly formFonts?: PdfFileOptions['formFonts']
    /** A snapshot of changed values, keyed by fully qualified form field name. */
    readonly onFormChange?: (values: PdfFormValues) => void
    /**
     * A snapshot of the highlights and comments the reader has added. The
     * `getPdfBlob()` of an opened PDF takes them as `annotations`.
     */
    readonly onAnnotationsChange?: (
        annotations: readonly PdfAnnotation[],
    ) => void
    /** Content Security Policy nonce for the built-in stylesheet. */
    readonly nonce?: string
    /** Optional extra class on the outer element, combined with classNames.root. */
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
    readonly centerOffset: number
    readonly rowHeight: number
    readonly rowStart: number
}

export interface ViewerPagePlacement extends ViewerPageLayout {
    readonly scale: number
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

export interface ViewerPageOverlayProps {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly index: number
    readonly scale: number
    readonly rotation: number
    readonly content: PdfPageContent
}

interface ViewerToolProps {
    /** Receives what keeps a tool from loading. */
    readonly onError: (error: unknown) => void
}

/** Toolbar, search and sidebar; a live preview loads them on demand. */
export interface ViewerTools {
    readonly Toolbar: ComponentType<ViewerToolbarProps & ViewerToolProps>
    readonly SearchBar: ComponentType<ViewerSearchBarProps & ViewerToolProps>
    readonly Sidebar: ComponentType<ViewerSidebarProps>
    /** Left out where a document cannot export some of its pages. */
    readonly Export?: ComponentType<ViewerExportProps>
    /** Left out where the reader cannot add to the document. */
    readonly annotations?: ViewerAnnotationTools
    /** Left out where the document is no file that could be an invoice. */
    readonly Invoice?: ComponentType<ViewerInvoiceProps>
}

interface ViewerInvoiceBaseProps extends ViewerToolProps {
    readonly part: ViewerPart
    /** The tab brings the styles of its view, as the viewer brings its own. */
    readonly unstyled: boolean
    readonly nonce: string | undefined
}

export interface ViewerCoverElement {
    focus(options: { readonly preventScroll: boolean }): void
}

/** The scrolling element with the pages, as far as the viewer uses it. */
export interface ScrollViewport {
    scrollTop: number
    scrollLeft: number
    readonly scrollWidth: number
    readonly clientWidth: number
    readonly clientHeight: number
    focus(options: { readonly preventScroll: boolean }): void
}

/** Finds the sidebar tab while it covers the pages of a narrow viewer. */
export type ViewerCover = RefObject<
    (() => ViewerCoverElement | undefined) | undefined
>

/** The tab beside the pages, which compares the invoice with them. */
export interface ViewerInvoiceTabProps extends ViewerInvoiceBaseProps {
    readonly document: PdfViewerDocument
    /** Goes to a value of the invoice on a page. */
    readonly goToPage: ViewerPageNavigation
    readonly cover: ViewerCover
    /** Keeps the tab as it is while the reader looks at the pages. */
    readonly isHidden: boolean
    /** Marks the values of the invoice that the pages show. */
    readonly onMarks: ViewerAnnotations['handler']['handleMarks']
    /** Name the report of the validation as the PDF downloads. */
    readonly source: PdfSource | undefined
    readonly fileName: string | undefined
    readonly isSource?: false
}

/** The invoice of an XML source, which has no pages to compare it with. */
interface ViewerInvoiceSourceProps extends ViewerInvoiceBaseProps {
    readonly document: ViewerInvoiceDocument
    /** Shows the invoice of an XML source in place of the pages. */
    readonly isSource: true
}

export type ViewerInvoiceProps =
    ViewerInvoiceTabProps | ViewerInvoiceSourceProps

export interface ViewerAnnotationTools {
    readonly List: ComponentType<ViewerAnnotationListProps>
    readonly Marks: ComponentType<ViewerMarksProps>
    readonly Comments: ComponentType<ViewerCommentsProps>
    /** Highlights for the selected text or, without any, for the match. */
    readonly readMarks: (options: {
        readonly pdf: PdfViewerDocument
        readonly viewer: unknown
        readonly rotation: number
        readonly match: PdfSearchMatch | undefined
    }) => Promise<PdfHighlight[]>
}

/** The viewer around an opened document. */
export interface ViewerShellProps extends Omit<
    PdfViewerProps,
    | 'source'
    | 'assetBaseUrl'
    | 'password'
    | 'onProgress'
    | 'rangeRequests'
    | 'onError'
> {
    readonly document: ViewerDocumentState
    readonly tools: ViewerTools
    /** Names a download without a `fileName`. */
    readonly source?: PdfSource
    /** Drawn above the text of every page. */
    readonly Overlay?: ComponentType<ViewerPageOverlayProps>
    /** Stays the same function. */
    readonly onError: (error: unknown) => void
}

export interface PdfViewerPageProps {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly session: object
    readonly Overlay: ComponentType<ViewerPageOverlayProps> | undefined
    readonly page: ViewerPagePlacement
    readonly rotation: ViewerRotation
    readonly goToPage: ViewerPageNavigation
    readonly matches: readonly PdfSearchMatch[]
    readonly activeMatch: PdfSearchMatch | undefined
    readonly formValues: PdfFormValues
    readonly onFormChange: (field: PdfFormField, value: string) => void
    readonly annotationTools: ViewerAnnotationTools | undefined
    /** What the reader has added to this page. */
    readonly annotations: readonly ViewerAnnotation[]
    readonly isPlacing: boolean
    readonly annotationHandler: ViewerAnnotations['handler']
    readonly onError: (error: unknown) => void
}

export interface ViewerMarksProps {
    readonly part: ViewerPart
    readonly items: readonly ViewerAnnotation[]
    readonly scale: number
}

export interface ViewerCommentsProps extends ViewerMarksProps {
    readonly index: number
    readonly rotation: number
    readonly isPlacing: boolean
    readonly handler: ViewerAnnotations['handler']
}

export interface ViewerAnnotationListProps {
    readonly part: ViewerPart
    readonly icons?: PdfViewerToolbarIcons
    readonly annotations: ViewerAnnotations
    readonly goToPage: ViewerPageNavigation
}

export type ViewerDocumentState =
    | { readonly status: 'opening'; readonly progress?: PdfViewerProgress }
    | { readonly status: 'failed' }
    | {
          readonly status: 'password'
          readonly incorrect: boolean
          readonly submit: (password: string) => void
      }
    | {
          readonly status: 'ready'
          readonly document: PdfViewerDocument
          readonly sizes: readonly PdfPageSize[]
          /**
           * The same for all revisions of one document. The viewer keeps its
           * page, zoom, search and form values for as long as it lasts.
           */
          readonly session: object
      }
    /** A source that holds XML, such as an invoice, instead of a PDF. */
    | { readonly status: 'xml'; readonly file: ViewerXmlFile }

export interface ViewerToolbarProps {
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
        | 'isSidebarShown'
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

export interface ViewerSelectProps {
    readonly part: ViewerPart
    readonly select: PdfViewerToolbarSelectProps
}

export interface ViewerSearchBarProps {
    readonly part: ViewerPart
    readonly search: ViewerSearch
    readonly icons?: PdfViewerToolbarIcons
}

export interface ViewerSidebarProps {
    readonly part: ViewerPart
    readonly document: PdfViewerDocument
    readonly session: object
    readonly sizes: readonly PdfPageSize[]
    readonly tab: PdfViewerSidebarTab
    /** Keeps the tab as it is while the reader looks at the pages. */
    readonly isHidden: boolean
    readonly activePage: number
    readonly rotation: ViewerRotation
    readonly ratio: number
    readonly goToPage: ViewerPageNavigation
    readonly onTab: (tab: PdfViewerSidebarTab) => void
    readonly onError: (error: unknown) => void
    readonly canExportPages: boolean
    readonly canAnnotate: boolean
    readonly canReadInvoice: boolean
    /** The content of every tab but the thumbnails and the outline. */
    readonly children?: ReactNode
}

/** The pages of a PDF on their way into a new one, named by their index. */
export interface PageArrangement {
    readonly order: readonly number[]
    /** Added to the rotation a page already has. */
    readonly rotations: ReadonlyMap<number, PageRotation>
    readonly selected: ReadonlySet<number>
    /** The page the keyboard acts on, once someone used the list. */
    readonly active?: number
    /** Where the next range starts. */
    readonly anchor?: number
    /** The PDFs of the new file in their order, the open document among them. */
    readonly files: readonly ViewerFile[]
}

/** A file from a file input. */
export type PickedFile = Blob & { readonly name: string }

/** A PDF to merge, or the open document if it has no `file`. */
export interface ViewerFile {
    readonly id: number
    readonly file?: PickedFile
}

type ArrangePages = (
    change: (pages: PageArrangement) => PageArrangement,
) => void

export interface ViewerMergeProps {
    readonly part: ViewerPart
    readonly icons?: PdfViewerToolbarIcons
    readonly pages: PageArrangement
    readonly arrange: ArrangePages
    /** Says what changed, for people who cannot see the list. */
    readonly announce: (message: ViewerMessage) => void
}

/** What the export writes; see {@link PdfFileOptions}. */
export type ViewerExportParts = Required<
    Pick<PdfFileOptions, 'pages' | 'before' | 'after'>
>

export interface ViewerExportProps {
    readonly part: ViewerPart
    readonly icons?: PdfViewerToolbarIcons
    readonly document: PdfViewerDocument
    readonly sizes: readonly PdfPageSize[]
    readonly ratio: number
    readonly activePage: number
    readonly goToPage: ViewerPageNavigation
    readonly pages: PageArrangement
    readonly arrange: ArrangePages
    readonly isBusy: boolean
    /** Resolves with the error when the export failed. */
    readonly onExport: (parts: ViewerExportParts) => Promise<unknown>
}

export interface PdfViewerLogicResult {
    readonly state: {
        readonly part: ViewerPart
        readonly unstyled: boolean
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
        readonly ratio: number
        readonly activePage: number
        readonly pageMode: PdfViewerPageMode
        readonly theme: PdfViewerTheme
        readonly sidebarTab: PdfViewerSidebarTab | undefined
        /** False as well for a tab that made way for the pages it covers. */
        readonly isSidebarShown: boolean
        readonly sidebarEnabled: boolean
        readonly canExportPages: boolean
        readonly exportPages: PageArrangement
        readonly canAnnotate: boolean
        readonly canReadInvoice: boolean
        /** The XML of an XML source, which the viewer shows as an invoice. */
        readonly xmlDocument: ViewerInvoiceDocument | undefined
        readonly annotations: ViewerAnnotations
        readonly search: ViewerSearch
        readonly forms: ViewerForms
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
        readonly handleArrange: ViewerExportProps['arrange']
        readonly handleExportPages: ViewerExportProps['onExport']
        readonly handlePrint: () => void
        readonly handleFullscreen: () => void
        readonly handleToggleSidebar: () => void
        readonly handleSidebarTab: (tab: PdfViewerSidebarTab) => void
        readonly handlePageMode: (value: string) => void
        readonly handleTheme: (value: string) => void
        readonly handleKeyboard: (event: KeyboardEvent<HTMLElement>) => void
        readonly goToPage: ViewerPageNavigation
        readonly handleError: (error: unknown) => void
    }
    readonly refs: {
        readonly viewport: RefObject<HTMLDivElement | null>
        readonly viewer: RefObject<HTMLElement | null>
        readonly cover: ViewerCover
    }
}

export interface ViewerPartProps {
    readonly 'data-pdf-part': string
    readonly className: string | undefined
}

export interface ViewerForms {
    readonly values: PdfFormValues
    readonly change: (field: PdfFormField, value: string) => void
}

/** What the reader of the PDF learns about its invoice data. */
export type ViewerInvoiceState = { readonly file?: PdfInvoiceFile } & (
    XmlInvoiceReading | { readonly status: 'loading' | 'absent' | 'failed' }
)

export interface BrowserCanvas {
    width: number
    height: number
    getContext(
        type: '2d',
        options: { readonly alpha: boolean },
    ): {
        putImageData(image: object, x: number, y: number): void
        drawImage(image: object, x: number, y: number): void
    } | null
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
