import type { DocumentInput } from '../ir/Types/input.ts'
import { isElement } from '../jsx/element.ts'
import { evaluate, evaluateSync } from '../jsx/evaluate.ts'
import { raceAbort, throwIfAborted } from './abort.ts'
import { createBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { encodeDocument } from './encode.ts'
import { toRentnerPdfError } from './errors.ts'
import { normalizeTheme } from '../theme/normalize.ts'
import { registerBackend } from './markup.ts'
import { engineNumbers } from './options.ts'
import { pdfBytes } from './pdf-bytes.ts'
import { renderBatch } from './render-many.ts'
import { toRenderResult, toWarning } from './render-result.ts'
import { pdfStream } from './render-stream.ts'
import type { Backend } from './Types/backend.ts'
import type { Engine, EngineOptions, RenderInput } from './Types/engine.ts'
import type { SourceLocator } from './Types/errors.ts'
import type {
    BatchOptions,
    BatchResult,
    RenderOptions,
} from './Types/render-options.ts'
import type { PdfBytes, RenderResult } from './Types/render-result.ts'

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

/**
 * Creates an engine with its fonts; reuse it for every render. The engine
 * runs natively where the addon loads and on WebAssembly otherwise (see
 * `EngineOptions.backend`).
 */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    const numbers = engineNumbers(options)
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
                imageCacheBytes: numbers.imageCacheBytes,
                shapedRunsMax: numbers.shapedRunsMax,
                threads: numbers.threads,
                limits: numbers.limits,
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

    const render = async (
        input: RenderInput,
        signal: AbortSignal | undefined,
    ): Promise<PdfBytes> => {
        throwIfAborted(signal)
        const { document, locate } = await prepare(input)
        throwIfAborted(signal)
        try {
            const pdf = backend.render(encodeDocument(document), signal)
            return pdfBytes(await raceAbort(pdf, signal))
        } catch (error) {
            return rethrow(error, locate)
        }
    }

    const renderDetailed = async (
        input: RenderInput,
        signal: AbortSignal | undefined,
    ): Promise<RenderResult> => {
        throwIfAborted(signal)
        const { document, locate } = await prepare(input)
        throwIfAborted(signal)
        try {
            const result = backend.renderDetailed(
                encodeDocument(document),
                signal,
            )
            return toRenderResult(await raceAbort(result, signal), locate)
        } catch (error) {
            return rethrow(error, locate)
        }
    }

    // Twice the threads: a finished document that waits for an earlier
    // one does not leave a thread idle.
    const batchConcurrency = backend.name === 'wasm' ? 1 : backend.threads * 2

    const renderMany = (
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        batch: BatchOptions = {},
    ): AsyncIterable<BatchResult> =>
        renderBatch(documents, batch, batchConcurrency, renderDetailed)

    const engine: Engine = {
        backend: backend.name,
        themeWarnings,
        threads: backend.threads,
        render: (input, renderOptions?: RenderOptions) =>
            render(input, renderOptions?.signal),
        renderDetailed: (input, renderOptions?: RenderOptions) =>
            renderDetailed(input, renderOptions?.signal),
        renderSync: (input, renderOptions?: RenderOptions) => {
            throwIfAborted(renderOptions?.signal)
            const { document, locate } = prepareSync(input)
            try {
                return pdfBytes(backend.renderSync(encodeDocument(document)))
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        // The overload with `stopOnError: true` narrows the results: the
        // batch throws instead of yielding a failure.
        renderMany: renderMany as Engine['renderMany'],
        renderToStream: (input, renderOptions?: RenderOptions) =>
            pdfStream((signal) => render(input, signal), renderOptions?.signal),
        stats: () => backend.stats(),
    }
    // `@rentnerkev/pdf/react` renders markup through the same backend.
    registerBackend(engine, backend)
    return engine
}
