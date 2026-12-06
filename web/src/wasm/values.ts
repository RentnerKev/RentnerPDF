import { engineError, withEngineErrorData } from '../engine/errors.ts'
import type { DataChannel } from '../engine/channel.ts'
import type {
    BackendDebugPath,
    BackendRenderResult,
    BackendWarning,
    BackendWrapDiagnostic,
} from '../engine/Types/backend.ts'
import type { EngineErrorData } from '../engine/Types/errors.ts'
import type { EngineStats } from '../engine/Types/render-options.ts'
import type {
    EngineOptions,
    WasmBufferSource,
    WasmRenderReport,
} from './binding.generated.js'
import type { WasmBinding } from './loader.ts'

/** A font in registration order, identified as a user or default font. */
export type RegisteredFont = readonly [bytes: Uint8Array, isDefault: boolean]

/** Values the WASM backend uses, regardless of the installed glue version. */
export interface WasmEngine {
    readonly maxInputBytes: number
    readonly maxAssetBytes: number
    readonly maxFontBytes: number
    render(input: Uint8Array, assets: Uint8Array[]): Uint8Array
    renderDetailed(input: Uint8Array, assets: Uint8Array[]): BackendRenderResult
    renderMarkup(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
    ): Uint8Array
    renderMarkupDetailed(
        markup: Uint8Array,
        assets: Uint8Array[],
        channel?: DataChannel,
    ): BackendRenderResult
    stats(): EngineStats
    themeWarnings(): readonly BackendWarning[]
    registerFont(font: Uint8Array): void
    free(): void
}

interface LegacyEngine extends WasmEngine {
    registerDefaultFont(font: Uint8Array): void
}

interface LegacyBinding {
    readonly Engine: {
        new (options: EngineOptions): LegacyEngine
        withFonts?(
            options: EngineOptions,
            fonts: readonly RegisteredFont[],
        ): LegacyEngine
    }
    markupDebugPaths(markup: Uint8Array): BackendDebugPath[]
}

// Older glue loaded through RENTNERPDF_WASM_PATH can still use the same IR.
const hasTypedValues = (binding: WasmBinding): boolean =>
    typeof binding.EngineFailure === 'function'

const legacyBinding = (binding: unknown): LegacyBinding =>
    binding as LegacyBinding

/**
 * RuntimeError covers WebAssembly traps and panics. The stack overflow
 * names differ between V8/JavaScriptCore and SpiderMonkey.
 */
export const isWasmTrap = (error: unknown): error is Error =>
    error instanceof Error &&
    (error.name === 'RuntimeError' ||
        error.name === 'RangeError' ||
        error.name === 'InternalError')

const typedArrayPrototype: object = Object.getPrototypeOf(Uint8Array.prototype)

const typedArrayGetter = <T>(key: PropertyKey) =>
    // oxlint-disable-next-line typescript/unbound-method -- called with the actual byte view as the receiver
    Object.getOwnPropertyDescriptor(typedArrayPrototype, key)?.get as (
        this: unknown,
    ) => T

const viewType = typedArrayGetter<string | undefined>(Symbol.toStringTag)
const byteLength = typedArrayGetter<number>('byteLength')
const byteOffset = typedArrayGetter<number>('byteOffset')
const buffer = typedArrayGetter<ArrayBufferLike>('buffer')

/** The actual dimensions, independent of properties shadowed on the input. */
function fixedView(bytes: Uint8Array, length: number): Uint8Array {
    return new Uint8Array(buffer.call(bytes), byteOffset.call(bytes), length)
}

function renderByteLength(bytes: Uint8Array): number {
    if (viewType.call(bytes) !== 'Uint8Array') {
        throw new TypeError('expected a Uint8Array')
    }
    return byteLength.call(bytes)
}

/** Checks asset and input sizes before any of their bytes cross the binding. */
export function prepareRenderBuffers(
    input: Uint8Array,
    assets: readonly Uint8Array[],
    maxInputBytes: number,
    maxAssetBytes: number,
): [Uint8Array, Uint8Array[]] {
    let assetBytes = 0
    const views = assets.map((asset) => {
        const length = renderByteLength(asset)
        assetBytes += length
        return fixedView(asset, length)
    })
    if (assetBytes > maxAssetBytes) {
        throw engineError(
            'LIMIT_EXCEEDED',
            `assets have ${assetBytes} bytes, the limit is ${maxAssetBytes}`,
        )
    }
    const inputBytes = renderByteLength(input)
    if (inputBytes > maxInputBytes) {
        throw engineError(
            'LIMIT_EXCEEDED',
            `input has ${inputBytes} bytes, the limit is ${maxInputBytes}`,
        )
    }
    return [fixedView(input, inputBytes), views]
}

/** Checks a font and creates a fixed view over the same bytes. */
export function prepareFont(font: Uint8Array, limit: number): Uint8Array {
    if (viewType.call(font) !== 'Uint8Array') {
        throw engineError('INVALID_DOCUMENT', 'invalid registered font')
    }
    const length = byteLength.call(font)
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
    input: Uint8Array,
    assets: Uint8Array[],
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
    const warning: WasmRenderReport['warning'] = (
        code,
        message,
        path,
        className,
        suggestion,
    ) => {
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
    let pageCount = 0
    const pdf = run({
        pages: (count) => {
            pageCount = count
        },
        warning,
        diagnostic: (pageIndex, path, reason, message) => {
            diagnostics.push({ pageIndex, path, reason, message })
        },
    })
    return { pdf, pageCount, warnings, diagnostics }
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

function instantiateLegacy(
    { Engine }: LegacyBinding,
    options: EngineOptions,
    fonts: readonly RegisteredFont[],
): WasmEngine {
    if (typeof Engine.withFonts === 'function') {
        return Engine.withFonts(options, fonts)
    }
    const engine = new Engine(options)
    try {
        for (const [bytes, isDefault] of fonts) {
            const font = prepareFont(bytes, engine.maxFontBytes)
            if (isDefault) engine.registerDefaultFont(font)
            else engine.registerFont(font)
        }
    } catch (error) {
        if (!isWasmTrap(error)) {
            try {
                engine.free()
            } catch {
                // Preserve the original registration error.
            }
        }
        throw error
    }
    return engine
}

export function instantiateEngine(
    binding: WasmBinding,
    options: EngineOptions,
    fonts: readonly RegisteredFont[],
): WasmEngine {
    if (!hasTypedValues(binding)) {
        return instantiateLegacy(legacyBinding(binding), options, fonts)
    }
    const limit = options.maxFontBytes
    const defaults = Uint8Array.from(fonts, ([, isDefault]) =>
        Number(isDefault),
    )
    const engine = binding.Engine.withFonts(options, defaults, {
        // Check each font as Rust reads it, in registration order.
        read: (index) =>
            prepareFont((fonts[index] as RegisteredFont)[0], limit),
    })
    return {
        get maxInputBytes() {
            return engine.maxInputBytes
        },
        get maxAssetBytes() {
            return engine.maxAssetBytes
        },
        get maxFontBytes() {
            return engine.maxFontBytes
        },
        render: (input, assets) =>
            engine.render(...renderBuffers(input, assets)),
        renderDetailed: (input, assets) =>
            collectReport((report) =>
                engine.renderDetailed(...renderBuffers(input, assets), report),
            ),
        renderMarkup: (markup, assets, channel) =>
            engine.renderMarkup(
                ...renderBuffers(markup, assets),
                channelIndices(channel),
            ),
        renderMarkupDetailed: (markup, assets, channel) =>
            collectReport((report) =>
                engine.renderMarkupDetailed(
                    ...renderBuffers(markup, assets),
                    channelIndices(channel),
                    report,
                ),
            ),
        stats: () => stats(engine.stats()),
        themeWarnings: () => {
            const { warning, warnings } = warningCollector()
            engine.themeWarnings({
                warning,
                pages: () => {},
                diagnostic: () => {},
            })
            return warnings
        },
        registerFont: (font) => engine.registerFont(font),
        free: () => engine.free(),
    }
}

/** Reads the alternating name/value strings returned by the glue. */
function* pairs(values: string[]): Generator<[string, string]> {
    for (let index = 0; index < values.length; index += 2) {
        yield [values[index] as string, values[index + 1] as string]
    }
}

export function prepareDebugMarkup(
    markup: Uint8Array,
    maxInputBytes: number,
): Uint8Array | undefined {
    const length = renderByteLength(markup)
    // Larger markup has no paths because the engine refused to render it.
    return length > maxInputBytes ? undefined : fixedView(markup, length)
}

export function markupDebugPaths(
    binding: WasmBinding,
    view: Uint8Array,
): readonly BackendDebugPath[] {
    if (!hasTypedValues(binding)) {
        return legacyBinding(binding).markupDebugPaths(view)
    }
    const values = binding.markupDebugPaths(view.byteLength, {
        read: () => view,
    })
    return Array.from(pairs(values), ([path, debug]) => ({ path, debug }))
}

/** Converts only a failure owned by the new binding. */
export function decodeWasmError(binding: WasmBinding, error: unknown): unknown {
    if (!hasTypedValues(binding) || !(error instanceof binding.EngineFailure)) {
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
