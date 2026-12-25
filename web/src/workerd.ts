// The entry Cloudflare Workers bundlers resolve through the `workerd`
// export condition: the root API, with createEngine() on the WebAssembly
// engine and the root functions on existing PDFs on an engine without
// fonts. The glue and its module, and the invoice reader's module, are
// imported statically, so Wrangler bundles them into the Worker; the root
// entry loads them at runtime from files or URLs, which a Worker does not
// have.
import { createEngine as createHostEngine } from './engine/create-engine.ts'
import type {
    Engine,
    EngineOptions,
    RenderInput,
} from './engine/Types/engine.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './engine/Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './engine/Types/page-export.types.ts'
import type { RenderOptions } from './engine/Types/render-options.types.ts'
import type { PdfBytes } from './engine/Types/render-result.types.ts'
import type { PdfSource } from './ir/Types/input.types.ts'
import { renderXmlInvoice as renderXmlInvoiceOnRoot } from './invoice/render-xml-invoice.ts'
import type { XmlInvoiceRenderOptions } from './invoice/Types/render-xml-invoice.types.ts'
import { useBundledInvoiceWasm } from './invoice/xml-invoice-reader.ts'
import invoiceModule from './wasm/pkg/rentnerpdf_invoice.wasm?module'
import * as glue from './wasm/pkg/rentnerpdf_wasm.js'
import wasmModule from './wasm/pkg/rentnerpdf_wasm_bg.wasm?module'
import { useBundledWasm } from './wasm/loader.ts'
import type { WasmBinding } from './wasm/Types/binding.types.ts'

export * from './index.ts'

useBundledInvoiceWasm(invoiceModule)

let instantiated: Promise<WasmBinding> | undefined

/**
 * Creates an engine in Cloudflare Workers, on the WebAssembly engine the
 * Worker bundles (`wasmModule` does not apply). A Worker cannot read the
 * bundled Noto Sans files: pass `fonts` (TrueType or OpenType files
 * imported as `Data` modules) and `defaultFont: false`, or an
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

let fontless: Promise<Engine> | undefined

/**
 * The engine of the root functions on existing PDFs, which need no fonts:
 * created on first use without any and reused. A failed creation is tried
 * again by the next call.
 */
function fontlessEngine(): Promise<Engine> {
    fontless ??= createEngine({ defaultFont: false }).catch(
        (error: unknown) => {
            fontless = undefined
            throw error
        },
    )
    return fontless
}

/**
 * The root `exportPages()`, on an engine without fonts: exporting pages of
 * a PDF needs none, and a Worker cannot read the bundled ones.
 */
export async function exportPages(
    source: PdfSource,
    options: ExportPagesOptions,
): Promise<PdfBytes> {
    return (await fontlessEngine()).exportPages(source, options)
}

/** The root `mergePdfs()`, on an engine without fonts like `exportPages()`. */
export async function mergePdfs(
    sources: readonly MergeSource[],
    options?: MergePdfsOptions,
): Promise<PdfBytes> {
    return (await fontlessEngine()).mergePdfs(sources, options)
}

/**
 * @experimental The root `getInvoiceFile()`, on an engine without fonts
 * like `exportPages()`.
 */
export async function getInvoiceFile(
    source: PdfSource,
    options?: GetInvoiceFileOptions,
): Promise<InvoiceFile | undefined> {
    return (await fontlessEngine()).getInvoiceFile(source, options)
}

/**
 * Not available in Cloudflare Workers: the root `render()` renders with a
 * default engine and the bundled Noto Sans files, which a Worker cannot
 * read. Rejects with a `TypeError`; create an engine with
 * `createEngine({ fonts, defaultFont: false })` and call `engine.render()`.
 */
export function render(
    _input: RenderInput,
    _options?: RenderOptions,
): Promise<PdfBytes> {
    return Promise.reject(
        new TypeError(
            'In Cloudflare Workers, render() has no default engine: a Worker cannot read the bundled fonts. Create an engine with createEngine({ fonts, defaultFont: false }) and call engine.render()',
        ),
    )
}

/**
 * @experimental The root `renderXmlInvoice()`, which in Cloudflare Workers
 * needs `options.engine`, such as one of
 * `createEngine({ fonts, defaultFont: false })`: without it, it rejects with
 * a `TypeError` like `render()`, which has no default engine here.
 */
export function renderXmlInvoice(
    xml: string | Uint8Array,
    options: XmlInvoiceRenderOptions,
): Promise<PdfBytes> {
    if (options.engine === undefined)
        return Promise.reject(
            new TypeError(
                'In Cloudflare Workers, renderXmlInvoice() needs options.engine: a Worker cannot read the bundled fonts of the default engine. Pass an engine of createEngine({ fonts, defaultFont: false })',
            ),
        )
    return renderXmlInvoiceOnRoot(xml, options)
}
