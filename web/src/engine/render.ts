import { createEngine } from './create-engine.ts'
import type { PdfSource } from '../ir/Types/input.types.ts'
import type { Engine, RenderInput } from './Types/engine.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './Types/page-export.types.ts'
import type {
    PreviewOptions,
    RenderOptions,
} from './Types/render-options.types.ts'
import type { PdfBytes } from './Types/render-result.types.ts'

let defaultEngine: Promise<Engine> | undefined

/**
 * The default engine, created on first use and reused: the bundled Noto Sans
 * fonts and default options. A failed creation is retried on the next call.
 */
export function getDefaultEngine(): Promise<Engine> {
    defaultEngine ??= createEngine().catch((error: unknown) => {
        defaultEngine = undefined
        throw error
    })
    return defaultEngine
}

/**
 * Renders with a default engine that is created on first use and reused:
 * the bundled Noto Sans fonts and default options. For your own fonts or
 * `strict` mode, create an engine with `createEngine()`.
 */
export async function render(
    input: RenderInput,
    options?: RenderOptions,
): Promise<PdfBytes> {
    const engine = await getDefaultEngine()
    return engine.render(input, options)
}

/**
 * Renders what `PdfPreview` shows with the engine of {@link render}; see
 * `Engine.renderPreview`.
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `PdfPreview`.
 */
export async function renderPreview(
    input: RenderInput,
    options?: PreviewOptions,
): Promise<PdfBytes> {
    const engine = await getDefaultEngine()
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
    const engine = await getDefaultEngine()
    return engine.exportPages(source, options)
}

/**
 * Merges PDFs with the engine of {@link render}; see `Engine.mergePdfs`.
 */
export async function mergePdfs(
    sources: readonly MergeSource[],
    options?: MergePdfsOptions,
): Promise<PdfBytes> {
    const engine = await getDefaultEngine()
    return engine.mergePdfs(sources, options)
}

/**
 * @experimental Reads the embedded invoice XML of a Factur-X or ZUGFeRD PDF
 * with the engine of {@link render}; see `Engine.getInvoiceFile`.
 */
export async function getInvoiceFile(
    source: PdfSource,
    options?: GetInvoiceFileOptions,
): Promise<InvoiceFile | undefined> {
    const engine = await getDefaultEngine()
    return engine.getInvoiceFile(source, options)
}
