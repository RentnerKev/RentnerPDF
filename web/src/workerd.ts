// The entry Cloudflare Workers bundlers resolve through the `workerd`
// export condition: the root API, with createEngine() on the WebAssembly
// engine and the root functions on existing PDFs on an engine without
// fonts. The glue and its module, and the invoice reader's module, are
// imported statically, so Wrangler bundles them into the Worker; the root
// entry loads them at runtime from files or URLs, which a Worker does not
// have.
import { createEngine as createHostEngine } from './engine/create-engine.ts'
import { raceAbort } from './engine/abort.ts'
import { useNoProjectFiles } from './engine/asset-base.ts'
import { openConfigured, pdfConfig } from './engine/pdf-config.ts'
import {
    defaultEngine,
    getDefaultEngine,
    useDefaultEngine,
} from './engine/render.ts'
import type { Engine, EngineOptions } from './engine/Types/engine.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './engine/Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './engine/Types/page-export.types.ts'
import type {
    ConfiguredEngine,
    PdfConfig,
} from './engine/Types/pdf-config.types.ts'
import type { PdfBytes } from './engine/Types/render-result.types.ts'
import type { PdfSource } from './ir/Types/input.types.ts'
import { openInvoiceWith } from './invoice/opened-invoice.ts'
import type {
    InvoiceProblem,
    InvoiceSource,
    OpenedInvoice,
    OpenInvoiceOptions,
} from './invoice/Types/open-invoice.types.ts'
import { useBundledInvoiceWasm } from './invoice/xml-invoice-reader.ts'
import invoiceModule from './wasm/pkg/rentnerpdf_invoice.wasm?module'
import * as glue from './wasm/pkg/rentnerpdf_wasm.js'
import wasmModule from './wasm/pkg/rentnerpdf_wasm_bg.wasm?module'
import { useBundledWasm } from './wasm/loader.ts'
import type { WasmBinding } from './wasm/Types/binding.types.ts'

export * from './index.ts'

useBundledInvoiceWasm(invoiceModule)
useNoProjectFiles()
// For render() and every other root function that renders a document.
useDefaultEngine((options) =>
    options === undefined
        ? Promise.reject(
              new TypeError(
                  'In Cloudflare Workers, a render needs your fonts, because a Worker cannot read the bundled ones. Call configurePdf({ fonts, defaultFont: false }) once, or create an engine with createEngine({ fonts, defaultFont: false }) and pass it as the option engine',
              ),
          )
        : createEngine(options),
)

let instantiated: Promise<WasmBinding> | undefined

/**
 * Creates an engine in Cloudflare Workers, on the WebAssembly engine the
 * Worker bundles (`wasmModule` does not apply). A Worker cannot read the
 * bundled Noto Sans files: pass `fonts` (TrueType, OpenType, WOFF2 or WOFF
 * files imported as `Data` modules) and `defaultFont: false`, or an
 * `assetBaseUrl` that serves `fonts/`.
 */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    if (options.defaultFont !== false && options.assetBaseUrl === undefined)
        throw new TypeError(
            'In Cloudflare Workers, pass fonts and defaultFont: false (or an assetBaseUrl that serves fonts/): a Worker cannot read the bundled fonts',
        )
    // A failed instantiation is tried again by the next call.
    instantiated ??= glue.default({ module_or_path: wasmModule }).then(
        () => glue,
        (error: unknown) => {
            instantiated = undefined
            throw error
        },
    )
    useBundledWasm(instantiated)
    return createHostEngine({
        ...options,
        backend: options.backend === 'native' ? 'native' : 'wasm',
    })
}

let fontless: ConfiguredEngine<Engine> | undefined

/** Whether `config` can have fonts. Of a function, only its call tells. */
function mayRender(config: PdfConfig): boolean {
    return (
        typeof config === 'function' ||
        config.defaultFont === false ||
        config.assetBaseUrl !== undefined
    )
}

/**
 * The engine of the root functions on existing PDFs, which need no fonts: the
 * one of `configurePdf()`, or else one without any that is created on first
 * use and reused. A failed creation is tried again by the next call.
 */
function pdfEngine(): Promise<Engine> {
    const config = pdfConfig()
    if (config !== undefined && mayRender(config.config))
        return getDefaultEngine()
    if (fontless !== undefined && fontless.config === config)
        return fontless.engine
    const engine = openConfigured(config, false, (options) =>
        createEngine({ ...options, defaultFont: false }),
    ).catch((error: unknown) => {
        if (fontless === opening) fontless = undefined
        throw error
    })
    const opening = { config, engine }
    fontless = opening
    return engine
}

/**
 * The root `exportPages()`, on an engine without fonts: exporting pages of
 * a PDF needs none, and a Worker cannot read the bundled ones.
 */
export async function exportPages(
    source: PdfSource,
    options: ExportPagesOptions,
): Promise<PdfBytes> {
    return (await pdfEngine()).exportPages(source, options)
}

/** The root `mergePdfs()`, on an engine without fonts like `exportPages()`. */
export async function mergePdfs(
    sources: readonly MergeSource[],
    options?: MergePdfsOptions,
): Promise<PdfBytes> {
    return (await pdfEngine()).mergePdfs(sources, options)
}

/**
 * The root `getInvoiceFile()`, on an engine without fonts like
 * `exportPages()`.
 */
export async function getInvoiceFile(
    source: PdfSource,
    options?: GetInvoiceFileOptions,
): Promise<InvoiceFile | undefined> {
    const engine = await raceAbort(pdfEngine(), options?.signal)
    return engine.getInvoiceFile(source, options)
}

/** The root `openInvoice()`, on an engine without fonts like `getInvoiceFile()`. */
export function openInvoice(
    source: InvoiceSource,
    options?: OpenInvoiceOptions,
): Promise<OpenedInvoice | InvoiceProblem> {
    return openInvoiceWith(
        {
            getInvoiceFile,
            withEngine: async (render, signal) =>
                render(await defaultEngine(signal)),
        },
        source,
        options,
    )
}
