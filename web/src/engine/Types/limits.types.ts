/**
 * Resource limits for untrusted documents (D-14), checked for each document
 * on its own. Absent fields keep their defaults; `Infinity` lifts one. A
 * document beyond a limit fails with `LIMIT_EXCEEDED` and the path of the
 * node.
 */
export interface Limits {
    /** Bytes of the encoded document (IR JSON or React markup). Default 256 MiB. */
    readonly maxInputBytes?: number
    /** Pages in the output, including pages created by overflow. Default 100,000. */
    readonly maxPages?: number
    /** Content nodes, table rows and cells included. Default 10,000,000. */
    readonly maxNodes?: number
    /**
     * Nesting depth of content nodes below a page. Default 60; the parsers
     * stop at about 63 levels (JSON) and 256 elements (React markup) anyway.
     */
    readonly maxDepth?: number
    /** Bytes of one `className` string. Default 16 KiB. */
    readonly maxClassNameBytes?: number
    /** Classes in one `className` string. Default 512. */
    readonly maxClasses?: number
    /** Bytes of all images, SVGs, letterhead PDFs and table data of a document. Default 256 MiB. */
    readonly maxAssetBytes?: number
    /** Pixels (width × height) of one image, read before decoding. Default 100,000,000. */
    readonly maxImagePixels?: number
    /**
     * Combined raster pixels per render. Each referenced asset buffer counts
     * once, including rasters within SVGs and assets already in the cache.
     * Default 1,000,000,000.
     */
    readonly maxTotalImagePixels?: number
    /**
     * Letterhead PDF parsing work per render, measured in bytes. Counts each
     * referenced PDF buffer and the work of embedding each selected page,
     * including cached assets. Default 256 MiB.
     */
    readonly maxLetterheadParseBytes?: number
    /**
     * Elements of one SVG as the engine will build them: `<use>` copies,
     * referenced content per reference, marker content per vertex, one per
     * 32 curve segments and 256 per filtered element. Default 200,000.
     */
    readonly maxSvgElements?: number
    /** UTF-8 bytes of one paragraph (a text node or a table cell). Default 4 MiB. */
    readonly maxTextBytes?: number
    /**
     * Bytes of one font file, and of the font in a WOFF2 or WOFF file,
     * checked when the font is registered. Default 64 MiB.
     */
    readonly maxFontBytes?: number
}

/**
 * `EngineOptions.limits`: limits to override, or `'unlimited'` to lift
 * every limit for trusted batch jobs.
 */
export type LimitsInput = Limits | 'unlimited'
