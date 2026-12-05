import { raceAbort, throwIfAborted } from './abort.ts'
import { loadBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { encodeDocument } from './encode.ts'
import { toRentnerPdfError } from './errors.ts'
import { fontBytes } from './fonts.ts'
import { ASYNC_DISPOSE, DISPOSE, EngineLifecycle } from './lifecycle.ts'
import { registerBackend } from './markup.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput as prepare,
    prepareInputSync as prepareSync,
} from './prepare.ts'
import { renderBatch } from './render-many.ts'
import { pdfBytes, toRenderResult } from './render-result.ts'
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
 * `EngineOptions.backend`). `close()` releases it.
 */
export async function createEngine(
    options: EngineOptions = {},
): Promise<Engine> {
    const prepared = prepareEngineOptions(options)
    const lifecycle = new EngineLifecycle()
    const loadingBackend = loadBackend(options.backend ?? 'auto', {
        module: options.wasmModule,
        assetBaseUrl: prepared.assetBaseUrl,
    })
    const loadingFonts = prepared.defaultFont
        ? loadDefaultFonts(prepared.assetBaseUrl)
        : []
    let backend: Backend
    try {
        const [defaultFonts, createBackend] = await Promise.all([
            loadingFonts,
            loadingBackend,
        ])
        backend = createBackend(
            { ...prepared.settings, defaultFonts },
            lifecycle.closeSignal,
        )
    } catch (error) {
        // Font read errors take precedence even when the binding fails first.
        await loadingFonts
        return rethrow(error)
    }
    const themeWarnings = engineThemeWarnings(
        prepared.themeWarnings,
        backend.themeWarnings,
    )

    const render = (
        input: RenderInput,
        signal: AbortSignal | undefined,
    ): Promise<PdfBytes> =>
        lifecycle.run(signal, async (call) => {
            throwIfAborted(call)
            const { document, locate } = await prepare(input, call)
            throwIfAborted(call)
            try {
                const encoded = encodeDocument(document)
                throwIfAborted(call)
                const pdf = lifecycle.track(backend.render(encoded, call))
                return pdfBytes(await raceAbort(pdf, call))
            } catch (error) {
                return rethrow(error, locate)
            }
        })

    const renderDetailed = (
        input: RenderInput,
        signal: AbortSignal | undefined,
    ): Promise<RenderResult> =>
        lifecycle.run(signal, async (call) => {
            throwIfAborted(call)
            const { document, locate } = await prepare(input, call)
            throwIfAborted(call)
            try {
                const encoded = encodeDocument(document)
                throwIfAborted(call)
                const result = lifecycle.track(
                    backend.renderDetailed(encoded, call),
                )
                return toRenderResult(await raceAbort(result, call), locate)
            } catch (error) {
                return rethrow(error, locate)
            }
        })

    // Twice the threads: a finished document that waits for an earlier
    // one does not leave a thread idle.
    const batchConcurrency = backend.name === 'wasm' ? 1 : backend.threads * 2

    // The batch is one call of the engine: closing the engine ends it.
    async function* renderMany(
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        batch: BatchOptions = {},
    ): AsyncGenerator<BatchResult, void, undefined> {
        const call = lifecycle.begin(batch.signal)
        try {
            yield* renderBatch(
                documents,
                { ...batch, signal: call.signal },
                batchConcurrency,
                renderDetailed,
            )
        } finally {
            call.end()
        }
    }

    const close = (): Promise<void> => lifecycle.close(() => backend.close())

    const engine: Engine = {
        backend: backend.name,
        version: backend.version,
        themeWarnings,
        threads: backend.threads,
        render: (input, renderOptions?: RenderOptions) =>
            render(input, renderOptions?.signal),
        renderDetailed: (input, renderOptions?: RenderOptions) =>
            renderDetailed(input, renderOptions?.signal),
        renderSync: (input, renderOptions?: RenderOptions) => {
            lifecycle.assertOpen()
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
        stats: () => {
            lifecycle.assertOpen()
            return backend.stats()
        },
        // Registers before it returns, so a render called right after the
        // call already sees the font; failures become rejections.
        registerFont: async (font) => {
            lifecycle.assertOpen()
            try {
                backend.registerFont(fontBytes(font, 'font'))
            } catch (error) {
                rethrow(error)
            }
        },
        close,
        [DISPOSE]: () => {
            void close()
        },
        [ASYNC_DISPOSE]: close,
    }
    // `@rentnerkev/pdf/react` renders markup through the same backend and
    // lifecycle.
    registerBackend(engine, backend, lifecycle)
    return engine
}
