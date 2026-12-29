import type { PdfElement } from '../../../jsx/Types/element.types.ts'

/**
 * The fixture files the corpus documents use (images, SVGs, the letterhead
 * PDF), as paths below `fixtures/`.
 */
export type CorpusImagePath =
    | 'images/rgb.png'
    | 'images/rgba.png'
    | 'images/photo.jpg'
    | 'images/frames.gif'
    | 'images/lossless.webp'
    | 'images/arrow.svg'
    | 'images/chart.svg'
    | 'images/dots.svg'
    | 'images/seal.svg'
    | 'images/transforms.svg'
    | 'pdf/letterhead.pdf'

/**
 * What a component makes for a corpus document, below `fixtures/`: a buffer of
 * the columnar channel or the drawing of a QR code.
 */
export type CorpusChannelPath =
    `channel/${string}.${'text' | 'ends' | 'values' | 'svg'}`

/** A corpus document as committed in `fixtures/documents`. */
export interface CorpusWire {
    /** The parsed IR JSON, image nodes referencing `assets` by index. */
    readonly ir: unknown
    /** The image and channel files below `fixtures/`, in asset index order. */
    readonly assets: readonly (CorpusImagePath | CorpusChannelPath)[]
    /** The buffers that components make, to commit by path. */
    readonly channel: ReadonlyMap<CorpusChannelPath, Uint8Array>
}

/** A document of the Phase 1 exit corpus (`fixtures/documents/<name>.json`). */
export interface CorpusDocument {
    /** File name without extension, in kebab case. */
    readonly name: string
    /** What the document exercises, for test names and the fixtures README. */
    readonly covers: string
    readonly element: PdfElement
}

/** `fixtures/fonts/corpus.json`: the user fonts every corpus engine registers. */
export interface CorpusFontsFile {
    /** Font files relative to the repository root, in registration order. */
    readonly fonts: readonly string[]
}

/** `fixtures/themes/corpus.json`: the theme every corpus engine reads. */
export interface CorpusThemeFile {
    /** Stylesheets below `fixtures/`, with their scope selectors. */
    readonly stylesheets: readonly {
        readonly path: string
        readonly scopes?: readonly string[]
    }[]
    readonly variables: Readonly<Record<`--${string}`, string>>
}
