import type { DocumentInput } from '../ir/Types/input.ts'
import { isElement } from '../jsx/element.ts'
import { evaluate, evaluateSync } from '../jsx/evaluate.ts'
import { createBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { encodeDocument } from './encode.ts'
import { toRentnerPdfError } from './errors.ts'
import { normalizeTheme } from '../theme/normalize.ts'
import { registerBackend } from './markup.ts'
import { pdfBytes } from './pdf-bytes.ts'
import { toRenderResult, toWarning } from './render-result.ts'
import type { Backend } from './Types/backend.ts'
import type { Engine, EngineOptions, RenderInput } from './Types/engine.ts'
import type { SourceLocator } from './Types/errors.ts'

interface Prepared {
    readonly document: DocumentInput
    readonly locate?: SourceLocator
}

// Elements are evaluated to the IR first; IR documents pass through.
const prepare = async (input: RenderInput): Promise<Prepared> =>
    isElement(input) ? evaluate(input) : { document: input }

const prepareSync = (input: RenderInput): Prepared =>
    isElement(input) ? evaluateSync(input) : { document: input }

const rethrow = (error: unknown, locate?: SourceLocator): never => {
    throw toRentnerPdfError(error, locate)
}

const MAX_CACHE_BYTES = 2 ** 32 - 1

const imageCacheBytes = ({ cache }: EngineOptions): number | undefined => {
    const bytes = cache?.imageBytesMax
    if (bytes === undefined) return undefined
    if (!Number.isInteger(bytes) || bytes < 0 || bytes > MAX_CACHE_BYTES) {
        throw new RangeError(
            `cache.imageBytesMax must be an integer from 0 to ${MAX_CACHE_BYTES}; got ${bytes}`,
        )
    }
    return bytes
}

/**
 * Creates an engine with its fonts; reuse it for every render. The engine
 * runs natively where the addon loads and on WebAssembly otherwise (see
 * `EngineOptions.backend`).
 */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    const cacheBytes = imageCacheBytes(options)
    const theme = normalizeTheme(options.theme, options.rootFontSize)
    const defaultFonts =
        options.defaultFont === false ? [] : await loadDefaultFonts()
    let backend: Backend
    try {
        backend = await createBackend(
            options.backend ?? 'auto',
            {
                fonts: options.fonts ?? [],
                defaultFonts,
                strict: options.strict ?? false,
                imageCacheBytes: cacheBytes,
                theme: theme.backend,
            },
            options.wasmModule,
        )
    } catch (error) {
        return rethrow(error)
    }
    const themeWarnings = Object.freeze([
        ...theme.warnings,
        ...backend.themeWarnings.map((warning) =>
            toWarning(warning, undefined),
        ),
    ])
    const engine: Engine = {
        backend: backend.name,
        themeWarnings,
        render: async (input) => {
            const { document, locate } = await prepare(input)
            try {
                return pdfBytes(await backend.render(encodeDocument(document)))
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        renderDetailed: async (input) => {
            const { document, locate } = await prepare(input)
            try {
                return toRenderResult(
                    await backend.renderDetailed(encodeDocument(document)),
                    locate,
                )
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        renderSync: (input) => {
            const { document, locate } = prepareSync(input)
            try {
                return pdfBytes(backend.renderSync(encodeDocument(document)))
            } catch (error) {
                return rethrow(error, locate)
            }
        },
    }
    // `@rentnerkev/pdf/react` renders markup through the same backend.
    registerBackend(engine, backend)
    return engine
}
