/// <reference lib="esnext.disposable" preserve="true" />
import type { DocumentInput, PdfSource } from '../../ir/Types/input.types.ts'
import type { ThemeInput } from '../../theme/Types/theme.types.ts'
import type { PdfElement } from '../../jsx/Types/element.types.ts'
import type { WasmModuleSource } from '../../wasm/Types/binding.types.ts'
import type { BackendChoice, BackendName } from './backend.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './invoice-file.types.ts'
import type { LimitsInput } from './limits.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './page-export.types.ts'
import type {
    BatchOptions,
    BatchRendered,
    BatchResult,
    EngineStats,
    PreviewOptions,
    RenderOptions,
} from './render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from './render-result.types.ts'

/**
 * What the engine renders: a JSX element (evaluated to the IR first; its root
 * must render a `Document`) or an IR document, for example from the
 * factories.
 */
export type RenderInput = PdfElement | DocumentInput

/**
 * The bytes of a TrueType, OpenType, WOFF2 or WOFF font file (the first font
 * of a collection). The string is a `data:` URL with them in base64. Only
 * `EngineOptions.fonts` also takes paths and other URLs.
 */
export type FontSource = string | Uint8Array | ArrayBuffer

/** Registered family preferences for one script and optional language range. */
export interface FontFallbackRule {
    /** A Unicode Script short name such as `Hani`, `Hebr` or `Arab`. */
    readonly script: string
    /** A case-insensitive BCP 47 prefix such as `ja` for `ja-JP`. Omit for all languages. */
    readonly language?: string
    /** Family names in order. A family becomes eligible when registered. */
    readonly families: readonly string[]
}

export interface EngineOptions {
    /**
     * TrueType, OpenType, WOFF2 or WOFF font files. The first font's family is
     * the default family; every font also serves as fallback for characters the
     * others lack, so the files of one family can split its characters. A
     * family defined here replaces the bundled font of the same name.
     *
     * A string is the path of a file, relative to the working directory, or a
     * URL. In a browser, a path is relative to the page. The files are read
     * when the engine starts, so a path from a user has no place here.
     * `Engine.registerFont` adds fonts later, from their bytes.
     */
    fonts?: readonly (FontSource | URL)[]
    /**
     * Fallback families by script and the effective `lang`. For example,
     * `{ script: 'Hani', language: 'ja', families: ['Noto Sans CJK JP'] }`
     * prefers a registered Japanese face for Han text. The explicit `fontFamily`
     * stack comes first, then matching rules (most specific language first,
     * declaration order for ties), then the implicit default and registration order.
     */
    fontFallback?: readonly FontFallbackRule[]
    /**
     * Registers the bundled Noto Sans family (Regular, Bold, Italic, Bold
     * Italic; Latin, Greek, Cyrillic). It is the default family when `fonts`
     * is empty. Defaults to `true`.
     */
    defaultFont?: boolean
    /**
     * Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
     * `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors, in tagged
     * documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` into
     * `INVALID_DOCUMENT` errors, and `MISSING_GLYPH` into a `FONT_NOT_FOUND`
     * error. `IGNORED_VARIANT`, `NO_EFFECT`, `UNREGISTERED_FONT` and
     * `UNKNOWN_PROPERTY` stay warnings, so components shared with a web UI
     * also render in strict mode, and so does `DEBUG_LAYOUT`.
     */
    strict?: boolean
    /**
     * Receives the warnings of every render that sets no `onWarning` of its
     * own, see `RenderOptions.onWarning`. Without any callback, methods that
     * do not return the warnings log each one once to the console if
     * `NODE_ENV` is `development`. `() => {}` turns that off.
     */
    onWarning?: (warning: RenderWarning) => void
    /**
     * Draws the boxes of the layout over the pages of every render, see
     * `RenderOptions.debugLayout`. It replaces that of the document, so
     * `false` turns off the boxes that a document asks for, but not those
     * of the option of a render. Set it with `configurePdf()` to see them
     * in the live preview, too.
     */
    debugLayout?: boolean | undefined
    /**
     * The app's design tokens on top of Tailwind's default theme (D-22):
     * `themeFromCss()` / `themeFromCssFile()` results, JS overrides such as
     * `{ '--color-brand': '#0f766e' }`, or a list of both. Override order:
     * Tailwind's theme, `@rentnerkev/pdf/tailwind.css`, paper values for
     * `--rentner-*`, the stylesheets' `@theme`, `:root` and scope
     * selectors, then the JS overrides. Problems never throw; see
     * `Engine.themeWarnings`.
     */
    theme?: ThemeInput
    /**
     * Root font size in CSS pixels: `rem` values and the default text size.
     * Defaults to 16, like browsers (`p-4` = 1rem = 12pt).
     */
    rootFontSize?: number
    /** Sizes of the engine's caches, which repeated renders share. */
    cache?: CacheOptions
    /**
     * Native backend: the engine's threads. At most this many documents
     * render at the same time, whatever the number of `render()` calls or
     * batches, and each render shapes its paragraphs on a pool of this
     * size. `'auto'` (the default) takes one per core. The output is the
     * same for every thread count. The WebAssembly backend renders on the
     * calling thread and ignores it.
     */
    threads?: number | 'auto'
    /**
     * Resource limits for untrusted documents, checked for each document
     * on its own: overrides of the defaults, or `'unlimited'` for trusted
     * batch jobs.
     */
    limits?: LimitsInput
    /**
     * The engine implementation. `auto` (the default) uses the native addon
     * when it loads for this platform and falls back to the WebAssembly
     * engine bundled in the package; `native` and `wasm` use only that
     * backend. Both render the same documents to the same bytes.
     */
    backend?: BackendChoice
    /**
     * WebAssembly backend: the compiled module (`rentnerpdf_wasm_bg.wasm`)
     * as bytes, a `WebAssembly.Module` or a URL, for runtimes that cannot
     * read it next to the package's JavaScript (Cloudflare Workers import it
     * as a module). Node.js and Bun read a `file:` URL from disk. Only the
     * first WebAssembly engine of a process loads it.
     */
    wasmModule?: WasmModuleSource
    /**
     * Where the WebAssembly engine and the default fonts are served from
     * when a bundler has moved the package's code away from its files, as
     * in browser bundles: the URL of a directory laid out like the
     * package's `dist`, with `wasm/pkg/` and `fonts/`, for example
     * `'/rentnerpdf/'` after copying those two directories there. A
     * relative URL resolves against `location`; its query, such as the
     * token of a signed URL, applies to every file. Defaults to the files next
     * to the package's modules, which Node.js and Bun read directly. Only
     * the first WebAssembly engine of a JavaScript realm loads the module.
     */
    assetBaseUrl?: string | URL
}

export interface CacheOptions {
    /**
     * Approximate memory in bytes for decoded images, SVGs and letterhead
     * PDFs, found by their content: the same logo in every invoice is read
     * once. The least recently used assets go first; `0` disables the
     * cache. An integer up to 4 GiB; defaults to 64 MiB.
     */
    imageBytesMax?: number
    /**
     * Shaped runs of text (up to 256 bytes each: labels, table cells,
     * short lines), found by font, script, language and text, so a text
     * that repeats within a document or across renders is shaped once.
     * Runs not used for a while go first; `0` disables the cache. Defaults
     * to 16,384 runs (about 4 MiB). The cache never changes the output.
     */
    shapedRunsMax?: number
}

export interface Engine {
    /** The backend this engine renders with. */
    readonly backend: BackendName
    /**
     * The version of the engine that renders, for example `1.0.0`: the
     * native addon's or the WebAssembly build's. It equals the package
     * version for bundled engines. A development override can load an
     * engine built from another version.
     */
    readonly version: string
    /**
     * `INVALID_THEME` warnings for the parts of `EngineOptions.theme` that
     * could not be read: imports that were not followed, malformed CSS,
     * invalid token values, undefined variables. Empty for a sound theme.
     */
    readonly themeWarnings: readonly RenderWarning[]
    /** The engine's thread count; always 1 on WebAssembly. */
    readonly threads: number
    /**
     * Evaluates the components, then renders: off the event loop on the
     * native backend (the engine's threads); on the calling thread on the
     * WebAssembly backend. Components may be `async`.
     */
    render(input: RenderInput, options?: RenderOptions): Promise<PdfBytes>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(
        input: RenderInput,
        options?: RenderOptions,
    ): Promise<RenderResult>
    /**
     * Renders on the calling thread; for scripts and CLIs. Components must be
     * synchronous: an `async` component fails with `INVALID_DOCUMENT`. An
     * aborted `signal` stops it only before it starts.
     */
    renderSync(input: RenderInput, options?: RenderOptions): PdfBytes
    /**
     * Renders many documents, each like `renderDetailed`, and yields their
     * results in input order as they are ready. Documents come from an
     * array, a generator or an async iterable (a database cursor, a
     * stream) and are read only when a slot is free (`concurrency`), so
     * memory stays bounded; limits apply to each document on its own. A
     * document that fails yields `{ ok: false, error }` unless
     * `stopOnError` is set. Breaking out of the loop cancels the documents
     * in progress. On WebAssembly documents render one after another.
     */
    renderMany(
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        options: BatchOptions & { readonly stopOnError: true },
    ): AsyncIterable<BatchRendered>
    renderMany(
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        options?: BatchOptions,
    ): AsyncIterable<BatchResult>
    /**
     * Renders like `render` and returns the PDF as a stream of chunks, for
     * example for `new Response(stream)`. The render starts at once; the
     * stream errors with the render's error, also when the engine is closed,
     * and cancelling it cancels the render. Together the chunks are the
     * bytes of `render`, and each has a buffer of its own.
     *
     * The size of the chunks and when they arrive may change in a minor
     * release. Today the engine writes the whole document before the first
     * chunk; later it may stream pages while it renders, so that an error
     * can follow after some chunks. An HTTP response has sent its status by
     * the time its body fails: use `render` to answer a failed render with
     * an error status.
     */
    renderToStream(
        input: RenderInput,
        options?: RenderOptions,
    ): ReadableStream<Uint8Array<ArrayBuffer>>
    /**
     * Renders what `PdfPreview` shows while a document is edited: the
     * changed pages in a compact form the browser draws on a canvas, or the
     * PDF where it has to. Return the bytes from the `render` function of
     * `PdfPreview` or from the server route it calls.
     *
     * ```ts
     * const bytes = await engine.renderPreview(<Invoice {...draft} />, {
     *     request,
     * })
     * return new Response(bytes)
     * ```
     *
     * The bytes are only for the `PdfPreview` of the same package version;
     * another version gets the PDF.
     *
     * @experimental Stable from v1.6.0 on, unless an incompatible change
     * follows after v1.5.0.
     */
    renderPreview(
        input: RenderInput,
        options?: PreviewOptions,
    ): Promise<PdfBytes>
    /**
     * Writes a new PDF with pages of an existing one, in any order and
     * turned if asked for. The pages keep their text, vector graphics,
     * images, links, form fields and layers; what belongs to the whole
     * document, such as signatures and standard conformance, does not carry
     * over. The docs describe it under "Export pages of a PDF".
     *
     * ```ts
     * const pdf = await engine.exportPages(source, {
     *     pages: [{ pageIndex: 2, rotate: 90 }, { from: 0, to: 1 }],
     * })
     * ```
     *
     * Rejects with `INVALID_PAGE_SELECTION` for pages the PDF does not
     * have, `UNSUPPORTED_PDF` for a damaged or encrypted file and
     * `LIMIT_EXCEEDED` beyond `limits.maxAssetBytes`, `maxPages` or
     * `maxLetterheadParseBytes`.
     */
    exportPages(
        source: PdfSource,
        options: ExportPagesOptions,
    ): Promise<PdfBytes>
    /**
     * Writes a new PDF with the pages of several others, one after the
     * other. Each file comes with all of its pages or with a selection. The
     * pages keep what `exportPages` keeps; form fields with the same name
     * stay separate fields. The docs describe it under "Merge PDFs".
     *
     * ```ts
     * const pdf = await engine.mergePdfs([
     *     cover,
     *     { pdf: report, pages: [{ from: 0, to: 4 }] },
     *     terms,
     * ])
     * ```
     *
     * Rejects with the codes of `exportPages`. `error.path` names the file,
     * such as `sources[1]`. The limits apply to all files together.
     */
    mergePdfs(
        sources: readonly MergeSource[],
        options?: MergePdfsOptions,
    ): Promise<PdfBytes>
    /**
     * Reads the embedded XML of a Factur-X or ZUGFeRD invoice: its name and
     * its bytes, or undefined without one. A file with a standard name such
     * as `factur-x.xml` or `xrechnung.xml` wins; without one, it is the
     * first XML file that looks like such an invoice. Neither the name nor
     * the XML is checked. The ZUGFeRD recipe describes it under "Uploaded
     * invoices".
     *
     * ```ts
     * const file = await engine.getInvoiceFile(upload)
     * if (file === undefined) throw new Error('not an e-invoice')
     * ```
     *
     * Rejects with `UNSUPPORTED_PDF` for a damaged or encrypted file and
     * `LIMIT_EXCEEDED` beyond `limits.maxAssetBytes` or
     * `maxLetterheadParseBytes`.
     */
    getInvoiceFile(
        source: PdfSource,
        options?: GetInvoiceFileOptions,
    ): Promise<InvoiceFile | undefined>
    /** Cache sizes and hit counts, and the renders in progress. */
    stats(): EngineStats
    /**
     * Registers another font file, also while renders run. A render uses
     * the fonts the engine has when its document reaches the engine (after
     * its components are evaluated), so renders already there keep their
     * output and later ones use the new font. It works like a font appended
     * to `EngineOptions.fonts`, except that the default family never
     * changes: a new family comes last in the fallback chain, a font of a
     * family registered before adds a face (a bold face, say) or characters
     * to it, and a family of the bundled Noto Sans replaces it. Rejects with
     * `UNSUPPORTED_FONT` or `LIMIT_EXCEEDED` (`limits.maxFontBytes`) and
     * leaves the fonts unchanged.
     */
    registerFont(font: FontSource): Promise<void>
    /**
     * Closes the engine. From the call on, renders, batches, `registerFont`
     * and `stats` fail with `ENGINE_CLOSED`; renders in progress are
     * cancelled and reject with `ABORTED` (with the `ENGINE_CLOSED` error as
     * `cause`), native ones at their next page or paragraph. Resolves once
     * they have stopped and the engine's memory, caches and threads are
     * released; calling it again returns the same promise.
     */
    close(): Promise<void>
    /** For `using engine = …`: starts `close()` without waiting for it. */
    [Symbol.dispose](): void
    /** For `await using engine = …`: `close()`. */
    [Symbol.asyncDispose](): Promise<void>
}
