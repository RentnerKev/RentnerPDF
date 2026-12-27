import type {
    PdfFileOptions,
    PdfPageOptions,
    RenderPageOptions,
} from '../../viewer/Types/viewer.types.ts'
import type { PreviewCache } from '../cache.ts'
import type { LiveDocument } from '../document.ts'
import type { Canvas } from './canvas.types.ts'
import type { PreviewPage } from './draw-list.types.ts'

export interface PreviewRenderOptions {
    /**
     * Pass it to `renderPreview`, also through your own request: it names the
     * visible pages and the content the preview has already.
     */
    readonly request: string
    /** Aborts when the preview no longer needs the answer. */
    readonly signal: AbortSignal
}

/** The bytes of `renderPreview`, or a response that carries them. */
export type PreviewAnswer = Uint8Array | ArrayBuffer | Blob | Response

export type PreviewRender<Input> = (
    input: Input,
    options: PreviewRenderOptions,
) => PreviewAnswer | Promise<PreviewAnswer>

/** What the preview shows: a live document or, as the fallback, a PDF. */
export type PreviewSnapshot =
    | { readonly kind: 'pages'; readonly document: LiveDocument }
    | { readonly kind: 'pdf'; readonly pdf: Blob }

export interface PreviewSessionOptions<Input> {
    readonly render: PreviewRender<Input>
    /**
     * Whether a server renders this input. The session finds out by the first
     * answer otherwise, and has one request at a time until then.
     */
    readonly isRemote?: (input: Input) => boolean
    readonly onChange: (snapshot: PreviewSnapshot) => void
    readonly onError: (error: unknown) => void
    /** Where the viewer's files are when a letterhead needs them. */
    readonly assetBaseUrl?: () => string | URL | undefined
}

/** A canvas on the screen. */
export interface PageView {
    readonly surface: Canvas
    readonly index: number
    readonly scale: number
}

/** What a document asks its session for. */
export interface PageSource {
    readonly cache: PreviewCache
    load(
        document: LiveDocument,
        index: number,
        options: PdfPageOptions,
    ): Promise<PreviewPage>
    paint(
        document: LiveDocument,
        surface: Canvas,
        index: number,
        options: RenderPageOptions,
    ): Promise<boolean>
    export(document: LiveDocument, options: PdfFileOptions): Promise<Blob>
}
