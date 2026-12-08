import { raceAbort, throwIfAborted } from './abort.ts'
import { loadBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { encodeDocument, withEncodedDocument } from './encode.ts'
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
import type { Backend, EncodedDocument } from './Types/backend.ts'
import type { Engine, EngineOptions, RenderInput } from './Types/engine.ts'
import type { SourceLocator } from './Types/errors.ts'
import type { BatchOptions, RenderOptions } from './Types/render-options.ts'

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

    const synchronousHandoff = backend.name === 'native'
    const closeSignal = lifecycle.closeSignal
    const failNoLocate = (error: unknown): never => {
        throwIfAborted(closeSignal)
        return rethrow(error, undefined)
    }

    const renderInput = <T, R>(
        renderEncoded: (
            document: EncodedDocument,
            signal: AbortSignal,
        ) => Promise<T>,
        resultOf: (result: T, locate: SourceLocator | undefined) => R,
    ) => {
        const dispatch = (
            document: Parameters<typeof encodeDocument>[0],
            call: AbortSignal,
        ): Promise<T> =>
            lifecycle.track(
                synchronousHandoff
                    ? withEncodedDocument(document, (encoded) =>
                          renderEncoded(encoded, call),
                      )
                    : renderEncoded(encodeDocument(document), call),
            )
        const finishNoLocate = (result: T): R => {
            throwIfAborted(closeSignal)
            return resultOf(result, undefined)
        }
        const renderWithCloseOnly = async (input: RenderInput): Promise<R> => {
            lifecycle.assertOpen()
            throwIfAborted(closeSignal)
            const { document, locate } = await prepare(input, closeSignal)
            throwIfAborted(closeSignal)
            let work: Promise<T>
            try {
                work = dispatch(document, closeSignal)
            } catch (error) {
                return rethrow(error, locate)
            }
            // Return the chained promise directly instead of attaching a
            // listener to the long-lived closeSignal: native renders cancel
            // via closeToken and WASM renders settle synchronously, avoiding
            // old-space AbortSignal listeners that retain output buffers.
            if (locate === undefined) {
                return work.then(finishNoLocate, failNoLocate)
            }
            return work.then(
                (result) => {
                    throwIfAborted(closeSignal)
                    return resultOf(result, locate)
                },
                (error: unknown) => {
                    throwIfAborted(closeSignal)
                    return rethrow(error, locate)
                },
            )
        }
        return (
            input: RenderInput,
            signal: AbortSignal | undefined,
        ): Promise<R> => {
            if (signal === undefined) return renderWithCloseOnly(input)
            return lifecycle.run(signal, async (call) => {
                throwIfAborted(call)
                const { document, locate } = await prepare(input, call)
                throwIfAborted(call)
                try {
                    const work = dispatch(document, call)
                    return resultOf(await raceAbort(work, call), locate)
                } catch (error) {
                    return rethrow(error, locate)
                }
            })
        }
    }

    const render = renderInput(backend.render, pdfBytes)
    const renderDetailed = renderInput(backend.renderDetailed, toRenderResult)

    const batchThreads = backend.name === 'wasm' ? 0 : backend.threads
    const renderMany = (
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        batch: BatchOptions = {},
    ) => renderBatch(documents, batch, batchThreads, renderDetailed, lifecycle)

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
                return pdfBytes(
                    synchronousHandoff
                        ? withEncodedDocument(document, (encoded) =>
                              backend.renderSync(encoded),
                          )
                        : backend.renderSync(encodeDocument(document)),
                )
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
