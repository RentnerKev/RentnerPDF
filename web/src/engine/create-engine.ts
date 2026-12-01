import { raceAbort, throwIfAborted } from './abort.ts'
import { createBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { encodeDocument } from './encode.ts'
import { toRentnerPdfError } from './errors.ts'
import { registerBackend } from './markup.ts'
import { pdfBytes } from './pdf-bytes.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput as prepare,
    prepareInputSync as prepareSync,
} from './prepare.ts'
import { renderBatch } from './render-many.ts'
import { toRenderResult } from './render-result.ts'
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
    const prepared = prepareEngineOptions(options)
    const defaultFonts = prepared.defaultFont ? await loadDefaultFonts() : []
    let backend: Backend
    try {
        backend = await createBackend(
            options.backend ?? 'auto',
            { ...prepared.settings, defaultFonts },
            options.wasmModule,
        )
    } catch (error) {
        return rethrow(error)
    }
    const themeWarnings = engineThemeWarnings(
        prepared.themeWarnings,
        backend.themeWarnings,
    )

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
