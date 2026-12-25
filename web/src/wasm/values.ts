import type { DataChannel } from '../engine/channel.ts'
import type {
    BackendDebugPath,
    BackendImageDiagnostic,
    BackendInvoiceFile,
    BackendProgress,
    BackendRenderResult,
    BackendWarning,
    BackendWrapDiagnostic,
} from '../engine/Types/backend.types.ts'
import type { EngineErrorData } from '../engine/Types/errors.types.ts'
import type { EngineStats } from '../engine/Types/render-options.types.ts'
import type {
    EngineOptions,
    WasmBufferSource,
    WasmRenderReport,
} from './abi.ts'
import type { RawWasmBinding } from './loader.ts'

/** A font in registration order, identified as a user or default font. */
export type RegisteredFont = readonly [bytes: Uint8Array, isDefault: boolean]

/** Values the WASM backend uses, regardless of the installed glue version. */
export interface WasmEngine {
    readonly maxInputBytes: number
    readonly maxAssetBytes: number
    readonly maxFontBytes: number
    // `progress` receives the render's progress; the glue of older builds
    // ignores it.
    render(
        input: Uint8Array,
        assets: Uint8Array[],
        progress?: BackendProgress,
    ): Uint8Array
    renderDetailed(
        input: Uint8Array,
        assets: Uint8Array[],
        progress?: BackendProgress,
    ): BackendRenderResult
    renderMarkup(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
        progress?: BackendProgress,
    ): Uint8Array
    renderMarkupDetailed(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
        progress?: BackendProgress,
    ): BackendRenderResult
    /** Absent in the glue of older builds, which render the PDF instead. */
    renderPreview?(
        input: Uint8Array,
        assets: Uint8Array[],
        request: string,
        progress?: BackendProgress,
    ): Uint8Array
    renderMarkupPreview?(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel: DataChannel | undefined,
        request: string,
        progress?: BackendProgress,
    ): Uint8Array
    exportPages(source: Uint8Array, pages: readonly number[]): Uint8Array
    mergePdfs(
        sources: readonly Uint8Array[],
        parts: readonly number[],
    ): Uint8Array
    getInvoiceFile(source: Uint8Array): BackendInvoiceFile | undefined
    stats(): EngineStats
    themeWarnings(): readonly BackendWarning[]
    registerFont(font: Uint8Array): void
    free(): void
}

/** The value conversions provided by the WebAssembly glue. */
export interface WasmValues {
    instantiateEngine(
        options: EngineOptions,
        fonts: readonly RegisteredFont[],
    ): WasmEngine
    prepareDebugMarkup(
        markup: Uint8Array,
        maxInputBytes: number,
    ): Uint8Array | undefined
    markupDebugPaths(markup: Uint8Array): readonly BackendDebugPath[]
    decodeWasmError(error: unknown): unknown
}

const typedArrayPrototype: object = Object.getPrototypeOf(Uint8Array.prototype)

const apply = Reflect.apply

function typedArrayGetter<T>(key: PropertyKey) {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- invoked with the actual byte view
    const getter = Object.getOwnPropertyDescriptor(typedArrayPrototype, key)
        ?.get as (this: unknown) => T
    return (view: unknown): T => apply(getter, view, [])
}

const viewType = typedArrayGetter<string | undefined>(Symbol.toStringTag)
const byteLength = typedArrayGetter<number>('byteLength')
const byteOffset = typedArrayGetter<number>('byteOffset')
const buffer = typedArrayGetter<ArrayBufferLike>('buffer')

/** Reads the actual length, including on views with shadowed properties. */
export function byteViewLength(view: Uint8Array): number {
    if (viewType(view) !== 'Uint8Array') {
        throw new TypeError('expected a Uint8Array')
    }
    return byteLength(view)
}

const borrowedReports = new WeakSet<WasmRenderReport>()
export const canReadReportInPlace = borrowedReports.has.bind(borrowedReports)

function borrowedReport(report: WasmRenderReport): WasmRenderReport {
    borrowedReports.add(report)
    return report
}

/* eslint-disable unicorn/consistent-function-scoping -- each adapter captures its loaded binding */
/** Creates the adapter shipped alongside the WebAssembly glue. */
export function createWasmValues(
    binding: RawWasmBinding,
    {
        engineError,
        withEngineErrorData,
    }: Pick<
        typeof import('../engine/errors.ts'),
        'engineError' | 'withEngineErrorData'
    >,
): WasmValues {
    /** The actual dimensions, independent of properties shadowed on the input. */
    function fixedView(bytes: Uint8Array, length: number): Uint8Array {
        return new Uint8Array(buffer(bytes), byteOffset(bytes), length)
    }

    /** Checks asset and input sizes before any of their bytes cross the binding. */
    function prepareRenderBuffers(
        input: Uint8Array,
        assets: readonly Uint8Array[],
        maxInputBytes: number,
        maxAssetBytes: number,
    ): [Uint8Array, Uint8Array[]] {
        let assetBytes = 0
        const views = assets.map((asset) => {
            const length = byteViewLength(asset)
            assetBytes += length
            return fixedView(asset, length)
        })
        if (assetBytes > maxAssetBytes) {
            throw engineError(
                'LIMIT_EXCEEDED',
                `assets have ${assetBytes} bytes, the limit is ${maxAssetBytes}`,
            )
        }
        const inputBytes = byteViewLength(input)
        if (inputBytes > maxInputBytes) {
            throw engineError(
                'LIMIT_EXCEEDED',
                `input has ${inputBytes} bytes, the limit is ${maxInputBytes}`,
            )
        }
        return [fixedView(input, inputBytes), views]
    }

    /** Checks a font and creates a fixed view over the same bytes. */
    function prepareFont(font: Uint8Array, limit: number): Uint8Array {
        if (viewType(font) !== 'Uint8Array') {
            throw engineError('INVALID_DOCUMENT', 'invalid registered font')
        }
        const length = byteLength(font)
        if (length > limit) {
            throw engineError(
                'LIMIT_EXCEEDED',
                `font has ${length} bytes, the limit is ${limit}`,
            )
        }
        try {
            return fixedView(font, length)
        } catch {
            throw engineError('INVALID_DOCUMENT', 'invalid registered font')
        }
    }

    function renderBuffers(
        [input, assets]: readonly [Uint8Array, Uint8Array[]],
        progress: BackendProgress | undefined,
    ): [Uint32Array, WasmBufferSource] {
        const lengths = new Uint32Array(assets.length + 1)
        lengths[0] = input.byteLength
        for (const [index, asset] of assets.entries()) {
            lengths[index + 1] = asset.byteLength
        }
        return [
            lengths,
            {
                read: (index) =>
                    index === 0 ? input : (assets[index - 1] as Uint8Array),
                progress,
            },
        ]
    }

    const channelKeys = ['text', 'ends', 'values'] as const

    function channelIndices(channel: DataChannel | null | undefined) {
        if (channel === undefined || channel === null) return undefined
        const indices = new Float64Array(channelKeys.length).fill(-1)
        for (const [index, key] of channelKeys.entries()) {
            let value: unknown
            try {
                value = Reflect.get(channel, key)
            } catch {
                throw engineError(
                    'INVALID_DOCUMENT',
                    'the channel must be an object',
                )
            }
            if (value === undefined) continue
            if (
                typeof value !== 'number' ||
                !Number.isInteger(value) ||
                value < 0 ||
                value > 0xffffffff
            ) {
                // Rust reports the first invalid index. Do not read later keys.
                indices[index] = Number.NaN
                break
            }
            indices[index] = value
        }
        return indices
    }

    function warningCollector() {
        const warnings: BackendWarning[] = []
        function warning(
            code: string,
            message: string,
            path: string | undefined,
            className: string | undefined,
            suggestion: string | undefined,
        ): void {
            warnings.push({
                code,
                message,
                ...(path === undefined ? {} : { path }),
                ...(className === undefined ? {} : { className }),
                ...(suggestion === undefined ? {} : { suggestion }),
            })
        }
        return { warning, warnings }
    }

    function collectReport(
        run: (report: WasmRenderReport) => Uint8Array,
    ): BackendRenderResult {
        const { warning, warnings } = warningCollector()
        const diagnostics: BackendWrapDiagnostic[] = []
        const imageDiagnostics: BackendImageDiagnostic[] = []
        let pageCount = 0
        const pdf = run(
            borrowedReport({
                pages: (count) => {
                    pageCount = count
                },
                warning,
                diagnostic: (pageIndex, path, reason, message) => {
                    diagnostics.push({ pageIndex, path, reason, message })
                },
                image: (image) => {
                    imageDiagnostics.push(image)
                },
            }),
        )
        return { pdf, pageCount, warnings, diagnostics, imageDiagnostics }
    }

    function stats(values: Float64Array): EngineStats {
        // The binding always returns these six counters in this order.
        return {
            shapedRuns: values[0] as number,
            shapedRunHits: values[1] as number,
            shapedRunMisses: values[2] as number,
            imageCacheBytes: values[3] as number,
            rendersActive: values[4] as number,
            rendersQueued: values[5] as number,
        }
    }

    function instantiateEngine(
        options: EngineOptions,
        fonts: readonly RegisteredFont[],
    ): WasmEngine {
        const limit = options.maxFontBytes
        const defaults = Uint8Array.from(fonts, ([, isDefault]) =>
            Number(isDefault),
        )
        const engine = invoke(() =>
            binding.Engine.withFonts(options, defaults, {
                // Check each font as Rust reads it, in registration order.
                read: (index) =>
                    prepareFont((fonts[index] as RegisteredFont)[0], limit),
            }),
        )
        const { maxInputBytes, maxAssetBytes, maxFontBytes } = engine
        function checkedBuffers(
            input: Uint8Array,
            assets: Uint8Array[],
            progress: BackendProgress | undefined,
        ) {
            return renderBuffers(
                prepareRenderBuffers(
                    input,
                    assets,
                    maxInputBytes,
                    maxAssetBytes,
                ),
                progress,
            )
        }
        return {
            maxInputBytes,
            maxAssetBytes,
            maxFontBytes,
            render: (input, assets, progress) =>
                invoke(() =>
                    engine.render(...checkedBuffers(input, assets, progress)),
                ),
            renderDetailed: (input, assets, progress) =>
                invoke(() =>
                    collectReport((report) =>
                        engine.renderDetailed(
                            ...checkedBuffers(input, assets, progress),
                            report,
                        ),
                    ),
                ),
            renderMarkup: (markup, assets, channel, progress) =>
                invoke(() =>
                    engine.renderMarkup(
                        ...checkedBuffers(markup, assets, progress),
                        channelIndices(channel),
                    ),
                ),
            renderMarkupDetailed: (markup, assets, channel, progress) =>
                invoke(() =>
                    collectReport((report) =>
                        engine.renderMarkupDetailed(
                            ...checkedBuffers(markup, assets, progress),
                            channelIndices(channel),
                            report,
                        ),
                    ),
                ),
            renderPreview: (input, assets, request, progress) =>
                invoke(() =>
                    engine.renderPreview(
                        ...checkedBuffers(input, assets, progress),
                        request,
                    ),
                ),
            renderMarkupPreview: (markup, assets, channel, request, progress) =>
                invoke(() =>
                    engine.renderMarkupPreview(
                        ...checkedBuffers(markup, assets, progress),
                        channelIndices(channel),
                        request,
                    ),
                ),
            exportPages: (source, pages) =>
                invoke(() =>
                    engine.exportPages(
                        fixedView(source, byteViewLength(source)),
                        pages,
                    ),
                ),
            mergePdfs: (sources, parts) =>
                invoke(() =>
                    engine.mergePdfs(
                        sources.map((source) =>
                            fixedView(source, byteViewLength(source)),
                        ),
                        parts,
                    ),
                ),
            getInvoiceFile: (source) =>
                invoke(() =>
                    engine.getInvoiceFile(
                        fixedView(source, byteViewLength(source)),
                    ),
                ),
            stats: () => stats(invoke(() => engine.stats())),
            themeWarnings: () => {
                const { warning, warnings } = warningCollector()
                invoke(() =>
                    engine.themeWarnings(
                        borrowedReport({
                            warning,
                            pages: () => {},
                            diagnostic: () => {},
                        }),
                    ),
                )
                return warnings
            },
            registerFont: (font) =>
                invoke(() =>
                    engine.registerFont(prepareFont(font, maxFontBytes)),
                ),
            free: () => engine.free(),
        }
    }

    /** Reads the alternating name/value strings returned by the glue. */
    function* pairs(values: string[]): Generator<[string, string]> {
        for (let index = 0; index < values.length; index += 2) {
            yield [values[index] as string, values[index + 1] as string]
        }
    }

    function prepareDebugMarkup(
        markup: Uint8Array,
        maxInputBytes: number,
    ): Uint8Array | undefined {
        const length = byteViewLength(markup)
        // Larger markup has no paths because the engine refused to render it.
        return length > maxInputBytes ? undefined : fixedView(markup, length)
    }

    function markupDebugPaths(view: Uint8Array): readonly BackendDebugPath[] {
        const values = invoke(() =>
            binding.markupDebugPaths(view.byteLength, { read: () => view }),
        )
        return Array.from(pairs(values), ([path, debug]) => ({ path, debug }))
    }

    /** Converts only a failure owned by the new binding. */
    function decodeWasmError(error: unknown): unknown {
        if (!(error instanceof binding.EngineFailure)) {
            return error
        }
        const { code, message, path, display } = error
        const details = error.details()
        // Accessors can trap. Only free once all values have been read.
        error.free()
        return withEngineErrorData(new Error(display), {
            code: code as EngineErrorData['code'],
            message,
            ...(path === undefined ? {} : { path }),
            ...(details.length === 0
                ? {}
                : { details: Object.fromEntries(pairs(details)) }),
        })
    }

    function invoke<T>(run: () => T): T {
        try {
            return run()
        } catch (error) {
            throw decodeWasmError(error)
        }
    }

    return {
        instantiateEngine,
        prepareDebugMarkup,
        markupDebugPaths,
        decodeWasmError,
    }
}
/* eslint-enable unicorn/consistent-function-scoping */
