// The raw binding bundled as rentnerpdf_wasm.js next to the ABI v1 module.
import { isLimitName } from '../engine/options.ts'
import type {
    BackendEncryption,
    BackendImageDiagnostic,
    BackendInvoiceFile,
} from '../engine/Types/backend.types.ts'
import { compile, WasmInstance } from './instance.ts'
export type {
    InitInput,
    InitOutput,
    WasmBufferSource,
} from './Types/binding.types.ts'
import { canReadReportInPlace } from './values.ts'
import { EngineFailure, WireReader, WireWriter } from './wire.ts'
import type {
    WasmRenderReport,
    InitInput,
    InitOutput,
    WasmBufferSource,
} from './Types/binding.types.ts'

export { createWasmValues } from './values.ts'
export { EngineFailure } from './wire.ts'

const Operation = {
    Version: 1,
    Create: 2,
    RegisterFont: 3,
    Render: 4,
    RenderDetailed: 5,
    RenderMarkup: 6,
    RenderMarkupDetailed: 7,
    DebugPaths: 8,
    Stats: 9,
    ThemeWarnings: 10,
    RenderPreview: 11,
    RenderMarkupPreview: 12,
    ExportPages: 13,
    MergePdfs: 14,
    InvoiceFile: 15,
    EncryptPdf: 16,
    SupplyDictionary: 17,
} as const

let active: WasmInstance | undefined
let loading: Promise<InitOutput> | undefined

function currentInstance(): WasmInstance {
    if (active === undefined) {
        throw new Error('RentnerPDF WebAssembly is not initialized')
    }
    return active
}

export default function init(
    input?:
        | { module_or_path: InitInput | Promise<InitInput> }
        | InitInput
        | Promise<InitInput>,
): Promise<InitOutput> {
    if (active !== undefined) return Promise.resolve(active.exports)
    loading ??= Promise.resolve()
        .then(() => {
            const source =
                input !== null &&
                typeof input === 'object' &&
                'module_or_path' in input
                    ? input.module_or_path
                    : input
            return (
                source ??
                new URL(
                    /* @vite-ignore */ './rentnerpdf_wasm_bg.wasm',
                    import.meta.url,
                )
            )
        })
        .then(compile)
        .then((module) => {
            active ??= new WasmInstance(module)
            return active.exports
        })
        .finally(() => {
            loading = undefined
        })
    return loading
}

/** Reinstantiates the current compiled module and invalidates its old engine handles. */
export function resetWasm(): void {
    const previous = currentInstance()
    previous.assertIdle()
    active = undefined
    active = new WasmInstance(previous.module)
}

type Channel = Float64Array | number[] | null | undefined
const noDefaultFonts: readonly number[] = []
const maxU32 = 0xffffffff

interface Options {
    strict: boolean
    imageCacheBytes?: number
    shapedRunsMax?: number
    rootFontSize?: number
    limits: Map<string, number>
    stylesheets: [
        css: string,
        scopes: string[],
        source: string | null | undefined,
    ][]
    variables: [name: string, value: string][]
    fallback: [
        script: string,
        families: string[],
        language: string | null | undefined,
    ][]
}

const settings = new WeakMap<EngineOptions, Options>()

function getOptions(options: EngineOptions): Options {
    const values = settings.get(options)
    if (values === undefined) {
        throw new Error('RentnerPDF WebAssembly engine options have been freed')
    }
    return values
}

/** Options for a new engine besides its fonts. */
export class EngineOptions {
    constructor() {
        settings.set(this, {
            strict: false,
            limits: new Map(),
            stylesheets: [],
            variables: [],
            fallback: [],
        })
    }

    get strict(): boolean {
        return getOptions(this).strict
    }

    set strict(value: boolean) {
        getOptions(this).strict = value
    }

    get imageCacheBytes(): number | undefined {
        return getOptions(this).imageCacheBytes
    }

    set imageCacheBytes(value: number | null | undefined) {
        getOptions(this).imageCacheBytes =
            value == null ? undefined : value >>> 0
    }

    get shapedRunsMax(): number | undefined {
        return getOptions(this).shapedRunsMax
    }

    set shapedRunsMax(value: number | null | undefined) {
        getOptions(this).shapedRunsMax = value == null ? undefined : value >>> 0
    }

    get rootFontSize(): number | undefined {
        return getOptions(this).rootFontSize
    }

    set rootFontSize(value: number | null | undefined) {
        getOptions(this).rootFontSize =
            value == null ? undefined : Math.fround(value)
    }

    get maxFontBytes(): number {
        const limit = getOptions(this).limits.get('maxFontBytes')
        if (limit === undefined) {
            return currentInstance().exports.rpdf_default_max_font_bytes() >>> 0
        }
        return limit === Infinity
            ? maxU32
            : Math.min(Math.trunc(limit), maxU32 - 1)
    }

    setLimit(name: string, value: number): void {
        if (!isLimitName(name)) {
            throw EngineFailure.invalidDocument(`unknown limit ${name}`)
        }
        if (!(value >= 0)) {
            throw EngineFailure.invalidDocument(
                'a resource limit must be non-negative or Infinity',
            )
        }
        getOptions(this).limits.set(name, value)
    }

    addThemeStylesheet(
        css: string,
        scopes: string[],
        source?: string | null,
    ): void {
        getOptions(this).stylesheets.push([css, scopes.slice(), source])
    }

    addThemeVariable(name: string, value: string): void {
        getOptions(this).variables.push([name, value])
    }

    addFontFallback(
        script: string,
        families: string[],
        language?: string | null,
    ): void {
        getOptions(this).fallback.push([script, families.slice(), language])
    }

    free(): void {
        settings.delete(this)
    }

    [Symbol.dispose](): void {
        this.free()
    }
}

function writeList<T>(
    request: WireWriter,
    values: Iterable<T> & { readonly length: number },
    write: (value: T) => void,
): void {
    request.u32(values.length)
    for (const value of values) write(value)
}

function creationRequest(
    options: EngineOptions,
    defaults: readonly number[] | Uint8Array,
): WireWriter {
    const values = getOptions(options)
    settings.delete(options)
    const request = new WireWriter()
    function string(value: string) {
        request.string(value)
    }
    request.bool(values.strict)
    request.optional(values.imageCacheBytes, (size) => request.u32(size))
    request.optional(values.shapedRunsMax, (count) => request.u32(count))
    request.u32(values.limits.size)
    for (const [name, value] of values.limits) {
        request.string(name)
        request.f64(value)
    }
    request.optional(values.rootFontSize, (size) => request.f64(size))
    writeList(request, values.stylesheets, ([css, scopes, source]) => {
        request.string(css)
        writeList(request, scopes, string)
        request.optional(source, string)
    })
    writeList(request, values.variables, ([name, value]) => {
        request.string(name)
        request.string(value)
    })
    writeList(request, values.fallback, ([script, families, language]) => {
        request.string(script)
        writeList(request, families, string)
        request.optional(language, string)
    })
    writeList(request, defaults, (flag) => request.bool((flag & 0xff) !== 0))
    return request
}

function reportWarnings(metadata: WireReader, report: WasmRenderReport): void {
    const count = metadata.u32()
    for (let index = 0; index < count; index++) {
        report.warning(
            metadata.string(),
            metadata.string(),
            metadata.optionalString(),
            metadata.optionalString(),
            metadata.optionalString(),
        )
    }
}

function reportRender(metadata: WireReader, report: WasmRenderReport): void {
    report.pages(metadata.u32())
    reportWarnings(metadata, report)
    const count = metadata.u32()
    for (let index = 0; index < count; index++) {
        report.diagnostic(
            metadata.u32(),
            metadata.string(),
            metadata.string(),
            metadata.string(),
        )
    }
    if (report.image === undefined || !metadata.hasRemaining()) return
    const imageCount = metadata.u32()
    for (let index = 0; index < imageCount; index++) {
        const image: BackendImageDiagnostic = {
            pageIndex: metadata.u32(),
            path: metadata.string(),
            widthPx: metadata.u32(),
            heightPx: metadata.u32(),
            effectiveDpiX: metadata.f64(),
            effectiveDpiY: metadata.f64(),
            embeddedBytes: metadata.u32(),
            embedding: metadata.string(),
        }
        report.image(image)
    }
}

function reportReader(
    bytes: Uint8Array<ArrayBuffer>,
    report: WasmRenderReport,
): WireReader {
    // The internal collector consumes the bytes during this call. Raw
    // callbacks can directly access and grow the exported WASM memory.
    return new WireReader(canReadReportInPlace(report) ? bytes : bytes.slice())
}

const finalizers =
    typeof FinalizationRegistry === 'undefined'
        ? undefined
        : new FinalizationRegistry<{ generation: symbol; handle: number }>(
              ({ generation, handle }) => {
                  if (active?.generation === generation)
                      active.exports.rpdf_engine_drop(handle)
              },
          )

/** An engine with its registered fonts. */
export class Engine {
    readonly #generation: symbol
    #handle: number
    readonly maxInputBytes: number
    readonly maxAssetBytes: number
    readonly maxFontBytes: number

    /** Creates an engine without fonts. Use `withFonts` to register fonts at creation. */
    constructor(
        options?: EngineOptions | null,
        fonts?: { defaults: Uint8Array | number[]; buffers: WasmBufferSource },
    ) {
        const instance = currentInstance()
        instance.assertIdle()
        const request = creationRequest(
            options ?? new EngineOptions(),
            fonts?.defaults ?? noDefaultFonts,
        )
        const [handle, maxInputBytes, maxAssetBytes, maxFontBytes] =
            instance.call(
                Operation.Create,
                0,
                request,
                fonts?.buffers,
                (result) => {
                    const metadata = new WireReader(result(0))
                    return [
                        metadata.u32(),
                        metadata.u32(),
                        metadata.u32(),
                        metadata.u32(),
                    ] as const
                },
            )
        this.#handle = handle
        this.#generation = instance.generation
        this.maxInputBytes = maxInputBytes
        this.maxAssetBytes = maxAssetBytes
        this.maxFontBytes = maxFontBytes
        finalizers?.register(
            this,
            { generation: this.#generation, handle },
            this,
        )
    }

    /** Requests and parses one font at a time in registration order. */
    static withFonts(
        options: EngineOptions,
        defaults: Uint8Array | number[],
        buffers: WasmBufferSource,
    ): Engine {
        return new Engine(options, { defaults, buffers })
    }

    #instance(): WasmInstance {
        const instance = currentInstance()
        if (this.#handle === 0 || this.#generation !== instance.generation) {
            throw new Error(
                'this RentnerPDF WebAssembly engine is no longer available',
            )
        }
        return instance
    }

    free(): void {
        const handle = this.#handle
        if (handle === 0) return
        const instance =
            active?.generation === this.#generation ? active : undefined
        instance?.assertIdle()
        this.#handle = 0
        finalizers?.unregister(this)
        instance?.exports.rpdf_engine_drop(handle)
    }

    [Symbol.dispose](): void {
        this.free()
    }

    registerDefaultFont(data: Uint8Array | number[]): void {
        this.#register(data, true)
    }

    registerFont(data: Uint8Array | number[]): void {
        this.#register(data, false)
    }

    #register(data: Uint8Array | number[], isDefault: boolean): void {
        const request = new WireWriter()
        request.bool(isDefault)
        this.#instance().call(
            Operation.RegisterFont,
            this.#handle,
            request,
            {
                read: () =>
                    Array.isArray(data) ? Uint8Array.from(data) : data,
            },
            () => undefined,
        )
    }

    render(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
    ): Uint8Array {
        return this.#render(Operation.Render, lengths, buffers)
    }

    renderDetailed(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        report: WasmRenderReport,
    ): Uint8Array {
        return this.#render(
            Operation.RenderDetailed,
            lengths,
            buffers,
            undefined,
            report,
        )
    }

    renderMarkup(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        channel?: Channel,
    ): Uint8Array {
        return this.#render(Operation.RenderMarkup, lengths, buffers, channel)
    }

    renderMarkupDetailed(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        channel: Channel,
        report: WasmRenderReport,
    ): Uint8Array {
        return this.#render(
            Operation.RenderMarkupDetailed,
            lengths,
            buffers,
            channel,
            report,
        )
    }

    /** The draw list or PDF a live preview asks for with `request`. */
    renderPreview(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        request: string,
        report: WasmRenderReport,
    ): Uint8Array {
        return this.#render(
            Operation.RenderPreview,
            lengths,
            buffers,
            undefined,
            report,
            request,
        )
    }

    renderMarkupPreview(
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        channel: Channel,
        request: string,
        report: WasmRenderReport,
    ): Uint8Array {
        return this.#render(
            Operation.RenderMarkupPreview,
            lengths,
            buffers,
            channel,
            report,
            request,
        )
    }

    #render(
        operation: number,
        lengths: Uint32Array | number[],
        buffers: WasmBufferSource,
        channel?: Channel,
        report?: WasmRenderReport,
        preview?: string,
    ): Uint8Array {
        const request = new WireWriter()
        writeList(request, lengths, (length) => request.u32(length))
        if (
            operation === Operation.RenderMarkup ||
            operation === Operation.RenderMarkupDetailed ||
            operation === Operation.RenderMarkupPreview
        ) {
            request.optional(channel, (indices) =>
                writeList(request, indices, (index) => request.f64(index)),
            )
        }
        if (preview !== undefined) request.string(preview)
        return this.#instance().call(
            operation,
            this.#handle,
            request,
            buffers,
            (result) => {
                const pdf = result(1).slice()
                const metadata = result(0)
                // The module of an older build reports nothing about previews.
                if (report !== undefined && metadata.length > 0)
                    reportRender(reportReader(metadata, report), report)
                return pdf
            },
        )
    }

    /**
     * The PDF of selected pages. `pages` holds the first page, the last page
     * and the rotation of every entry.
     */
    exportPages(source: Uint8Array, pages: readonly number[]): Uint8Array {
        const request = new WireWriter()
        request.u32(Math.ceil(pages.length / 3))
        for (const value of pages) request.u32(value)
        return this.#instance().call(
            Operation.ExportPages,
            this.#handle,
            request,
            { read: () => source },
            (result) => result(1).slice(),
        )
    }

    /** One PDF with the pages of several; `parts` as in `Backend.mergePdfs`. */
    mergePdfs(
        sources: readonly Uint8Array[],
        parts: readonly number[],
    ): Uint8Array {
        const request = new WireWriter()
        request.u32(sources.length)
        writeList(request, parts, (value) => request.u32(value))
        return this.#instance().call(
            Operation.MergePdfs,
            this.#handle,
            request,
            { read: (index) => sources[index] as Uint8Array },
            (result) => result(1).slice(),
        )
    }

    /** A PDF of this engine, encrypted; `seed` has 32 random bytes. */
    encryptPdf(
        source: Uint8Array,
        { userPassword, ownerPassword, permissions }: BackendEncryption,
        seed: Uint8Array,
    ): Uint8Array {
        const request = new WireWriter()
        request.string(userPassword)
        request.string(ownerPassword)
        request.u32(permissions)
        return this.#instance().call(
            Operation.EncryptPdf,
            this.#handle,
            request,
            { read: (index) => (index === 0 ? source : seed) },
            (result) => result(1).slice(),
        )
    }

    /** The embedded invoice XML of a PDF, undefined without one. */
    getInvoiceFile(source: Uint8Array): BackendInvoiceFile | undefined {
        return this.#instance().call(
            Operation.InvoiceFile,
            this.#handle,
            undefined,
            { read: () => source },
            (result) => {
                const name = new WireReader(result(0)).optionalString()
                return name === undefined
                    ? undefined
                    : { name, xml: result(1).slice() }
            },
        )
    }

    /** Shaped run count, hits, misses, image cache bytes, active and queued renders. */
    stats(): Float64Array {
        return this.#instance().call(
            Operation.Stats,
            this.#handle,
            undefined,
            undefined,
            (result) => {
                const metadata = new WireReader(result(0))
                const stats = new Float64Array(6)
                for (let index = 0; index < stats.length; index++)
                    stats[index] = metadata.f64()
                return stats
            },
        )
    }

    themeWarnings(report: WasmRenderReport): void {
        this.#instance().call(
            Operation.ThemeWarnings,
            this.#handle,
            undefined,
            undefined,
            (result) => {
                reportWarnings(reportReader(result(0), report), report)
            },
        )
    }
}

export function engineVersion(): string {
    return currentInstance().call(
        Operation.Version,
        0,
        undefined,
        undefined,
        (result) => new WireReader(result(0)).string(),
    )
}

/**
 * The slots of the dictionaries that the last call missed, one bit each, and
 * forgets them; none in an engine that has its dictionaries.
 */
export function takeMissingDictionaries(): number {
    return (active?.exports.rpdf_take_missing_dictionaries?.() ?? 0) >>> 0
}

/** Hands all engines the dictionary file for a slot. */
export function supplyDictionary(slot: number, file: Uint8Array): void {
    const request = new WireWriter()
    request.u32(slot)
    try {
        currentInstance().call(
            Operation.SupplyDictionary,
            0,
            request,
            { read: () => file },
            () => undefined,
        )
    } catch (error) {
        throw error instanceof EngineFailure ? new Error(error.message) : error
    }
}

export function irVersion(): number {
    return currentInstance().exports.rpdf_ir_version() >>> 0
}

/** Reads the debug attributes of React markup as alternating IR paths and values. */
export function markupDebugPaths(
    length: number,
    buffers: WasmBufferSource,
): string[] {
    const request = new WireWriter()
    request.u32(length)
    return currentInstance().call(
        Operation.DebugPaths,
        0,
        request,
        buffers,
        (result) => new WireReader(result(0)).pairs(),
    )
}
