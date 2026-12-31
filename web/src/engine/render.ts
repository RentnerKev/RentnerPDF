import { raceAbort } from './abort.ts'
import { isPage } from './asset-base.ts'
import { createEngine } from './create-engine.ts'
import { openConfigured, pdfConfig } from './pdf-config.ts'
import { pdfStream } from './render-stream.ts'
import type { PdfSource } from '../ir/Types/input.types.ts'
import type {
    Engine,
    EngineOptions,
    RenderInput,
} from './Types/engine.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './Types/page-export.types.ts'
import type { ConfiguredEngine } from './Types/pdf-config.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
} from './Types/render-options.types.ts'
import type { PdfBytes, RenderResult } from './Types/render-result.types.ts'

/** Creates the default engine; without a configuration, it gets no options. */
type CreateDefaultEngine = (
    options: EngineOptions | undefined,
) => Promise<Engine>

let createDefaultEngine: CreateDefaultEngine = createEngine
let shared: ConfiguredEngine<Engine> | undefined

/** Lets an entry create the default engine in its own way. */
export function useDefaultEngine(create: CreateDefaultEngine): void {
    createDefaultEngine = create
}

/**
 * The default engine, created on first use and reused: the options of
 * `configurePdf()`, or else the bundled Noto Sans fonts and default options. A
 * failed creation is retried on the next call.
 */
export function getDefaultEngine(): Promise<Engine> {
    const config = pdfConfig()
    // An engine with an older configuration finishes its renders.
    if (shared !== undefined && shared.config === config) return shared.engine
    const engine = openConfigured(config, isPage(), createDefaultEngine).catch(
        (error: unknown) => {
            if (shared === opening) shared = undefined
            throw error
        },
    )
    const opening = { config, engine }
    shared = opening
    return engine
}

/**
 * The default engine for a call that `signal` can stop while it is created,
 * for example while the function of `configurePdf()` loads fonts.
 */
export function defaultEngine(
    signal: AbortSignal | undefined,
): Promise<Engine> {
    return raceAbort(getDefaultEngine(), signal)
}

/**
 * Renders with a default engine that is created on first use and reused: it
 * has the bundled Noto Sans fonts and default options, or your own ones from
 * `configurePdf()`.
 */
export async function render(
    input: RenderInput,
    options?: RenderOptions,
): Promise<PdfBytes> {
    const engine = await defaultEngine(options?.signal)
    return engine.render(input, options)
}

/**
 * Renders with the engine of {@link render} and also returns the page count
 * and the warnings; see `Engine.renderDetailed`.
 */
export async function renderDetailed(
    input: RenderInput,
    options?: RenderOptions,
): Promise<RenderResult> {
    const engine = await defaultEngine(options?.signal)
    return engine.renderDetailed(input, options)
}

/**
 * Renders with the engine of {@link render} and returns the PDF as a stream
 * of chunks; see `Engine.renderToStream`.
 */
export function renderToStream(
    input: RenderInput,
    options?: RenderOptions,
): ReadableStream<Uint8Array<ArrayBuffer>> {
    return pdfStream(
        (signal) => render(input, { ...options, signal }),
        options?.signal,
    )
}

/**
 * Renders what `PdfPreview` shows with the engine of {@link render}; see
 * `Engine.renderPreview`.
 *
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export async function renderPreview(
    input: RenderInput,
    options?: PreviewOptions,
): Promise<PdfBytes> {
    const engine = await defaultEngine(options?.signal)
    return engine.renderPreview(input, options)
}

/**
 * Exports pages of an existing PDF with the engine of {@link render}; see
 * `Engine.exportPages`.
 */
export async function exportPages(
    source: PdfSource,
    options: ExportPagesOptions,
): Promise<PdfBytes> {
    const engine = await defaultEngine(options.signal)
    return engine.exportPages(source, options)
}

/**
 * Merges PDFs with the engine of {@link render}; see `Engine.mergePdfs`.
 */
export async function mergePdfs(
    sources: readonly MergeSource[],
    options?: MergePdfsOptions,
): Promise<PdfBytes> {
    const engine = await defaultEngine(options?.signal)
    return engine.mergePdfs(sources, options)
}

/**
 * Reads the embedded invoice XML of a Factur-X or ZUGFeRD PDF with the
 * engine of {@link render}; see `Engine.getInvoiceFile`.
 */
export async function getInvoiceFile(
    source: PdfSource,
    options?: GetInvoiceFileOptions,
): Promise<InvoiceFile | undefined> {
    const engine = await defaultEngine(options?.signal)
    return engine.getInvoiceFile(source, options)
}
