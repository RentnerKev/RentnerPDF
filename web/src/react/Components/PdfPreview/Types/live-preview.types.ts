import type { CSSProperties } from 'react'
import type { PreviewRender } from '../../../../preview/Types/session.types.ts'
import type { PdfPageBox } from '../../../../viewer/core.ts'
import type {
    PdfDocumentInput,
    PdfPreviewRenderer,
    PdfRendererSource,
    PlaceholderProps,
} from '../../../Types/preview.types.ts'
import type { PdfViewerProps } from '../../PdfViewer/Types/viewer.types.ts'

/**
 * A visible part of an element with an `id` or `data-*` attributes. The box of
 * a turned element is the rectangle around it.
 */
export interface PdfPreviewElement extends PdfPageBox {
    readonly id?: string
    /** The `data-*` attributes, named like in the DOM's `dataset`. */
    readonly dataset: Readonly<Record<string, string>>
    /** The zero-based page of this part. */
    readonly page: number
}

/** What `PdfPreview` takes for every document. */
export interface PdfPreviewOptions
    extends
        PlaceholderProps,
        Pick<
            PdfViewerProps,
            | 'classNames'
            | 'theme'
            | 'unstyled'
            | 'language'
            | 'nonce'
            | 'toolbarIcons'
            | 'toolbarSelect'
            | 'tooltip'
            | 'initialScale'
            | 'scale'
            | 'onScaleChange'
            | 'initialPageMode'
            | 'fileName'
            | 'assetBaseUrl'
        > {
    /**
     * Called with every error, also of a later document while the pages of an
     * earlier one stay. Without it and without `error`, errors go to the
     * console.
     */
    readonly onError?: ((error: unknown) => void) | undefined
    /** Called when an element with an `id` or `data-*` attributes is chosen. */
    readonly onElementClick?: (element: PdfPreviewElement) => void
    /** The viewer's toolbar, loaded on demand. Defaults to none. */
    readonly toolbar?: PdfViewerProps['toolbar']
    /** The viewer's sidebar, loaded on demand. Defaults to none. */
    readonly sidebar?: PdfViewerProps['sidebar']
    /** The accessible name. Defaults to "PDF preview" in English. */
    readonly title?: string
    readonly className?: string
    readonly style?: CSSProperties
}

export interface PdfPreviewProps extends PdfPreviewOptions {
    /**
     * The document to show, which the page renders itself. The preview renders
     * again when its content changes, as with `usePdf`; a missing document
     * shows `fallback`.
     */
    readonly document: PdfDocumentInput | null | undefined
    /**
     * What renders the document. Without it, all documents of the page share
     * one engine in a Web Worker, as with `usePdf`.
     */
    readonly engine?: PdfRendererSource<PdfPreviewRenderer> | undefined
}

export interface PdfLivePreviewProps<Input> extends PdfPreviewOptions {
    /**
     * The data of the document, for example a form's values. The preview
     * renders again when its content changes: plain objects, arrays, dates
     * and bytes are compared by their content, other objects by identity.
     */
    readonly input: Input
    /**
     * The URL of the route that renders `input` with `previewResponse()`,
     * such as `/api/invoice-preview`. It gets `input` as JSON, so dates
     * arrive as text; bytes and other values that JSON does not have are an
     * error.
     *
     * Or a function that returns the bytes of `renderPreview` for `input`,
     * from an engine in the browser or from your own request, for example
     * with own headers. Pass `request` on to `renderPreview`, and use `signal`
     * to cancel your request. Another function alone does not render again, so
     * everything the document shows, its language for example, belongs in
     * `input`.
     */
    readonly render: string | PreviewRender<Input>
}
