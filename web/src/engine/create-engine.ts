import { raceAbort, throwIfAborted } from './abort.ts'
import { arrayBufferBytes } from './array-buffer-bytes.ts'
import { loadBackend } from './backend.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { withEncodedDocument } from './encode.ts'
import { toRentnerPdfError } from './errors.ts'
import { fontBytes } from './fonts.ts'
import { ASYNC_DISPOSE, DISPOSE, EngineLifecycle } from './lifecycle.ts'
import { registerBackend } from './markup.ts'
import { mergeParts, pageEntries, pdfSourceBytes } from './page-export.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput as prepare,
    prepareInputSync as prepareSync,
} from './prepare.ts'
import { localPreview } from './preview.ts'
import { progressReporter, resultPages } from './progress.ts'
import { renderBatch } from './render-many.ts'
import { toRenderResult } from './render-result.ts'
import { pdfStream } from './render-stream.ts'
import type {
    Backend,
    BackendProgress,
    EncodedDocument,
} from './Types/backend.ts'
import type { Engine, EngineOptions, RenderInput } from './Types/engine.ts'
import type { SourceLocator } from './Types/errors.ts'
import type {
    BatchOptions,
    PreviewOptions,
    RenderOptions,
    RenderProgress,
} from './Types/render-options.ts'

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
    const onError = (error: unknown, locate?: SourceLocator): never => {
        throwIfAborted(closeSignal)
        return rethrow(error, locate)
    }

    const renderInput = <T, R>(
        renderEncoded: (
            document: EncodedDocument,
            signal: AbortSignal,
            progress: BackendProgress | undefined,
        ) => Promise<T>,
        resultOf: (result: T, locate: SourceLocator | undefined) => R,
    ): ((
        input: RenderInput,
        signal: AbortSignal | undefined,
        onProgress?: (progress: RenderProgress) => void,
    ) => Promise<R>) => {
        const onOk = (result: T, locate?: SourceLocator): R => {
            throwIfAborted(closeSignal)
            return resultOf(result, locate)
        }
        return (
            input: RenderInput,
            signal: AbortSignal | undefined,
            onProgress?: (progress: RenderProgress) => void,
        ): Promise<R> =>
            lifecycle.run(signal, async (call) => {
                throwIfAborted(call)
                const reporter = progressReporter(onProgress, call)
                const { document, locate } = await prepare(input, call)
                throwIfAborted(call)
                try {
                    const rendering = lifecycle.track(
                        withEncodedDocument(
                            document,
                            (encoded) =>
                                renderEncoded(encoded, call, reporter?.report),
                            synchronousHandoff,
                        ),
                    )
                    // The engine's last update comes before its result; a
                    // callback that threw fails the render now.
                    const work =
                        reporter === undefined
                            ? rendering
                            : rendering.then((result) => {
                                  reporter.finish(resultPages(result))
                                  return result
                              })
                    if (signal !== undefined) {
                        return resultOf(await raceAbort(work, call), locate)
                    }
                    // Chain directly instead of attaching to long-lived closeSignal:
                    // native cancels via closeToken and WASM settles synchronously.
                    return locate === undefined
                        ? work.then(onOk, onError)
                        : work.then(
                              (result) => onOk(result, locate),
                              (error: unknown) => onError(error, locate),
                          )
                } catch (error) {
                    return rethrow(error, locate)
                }
            })
    }

    const render = renderInput(backend.render, arrayBufferBytes)
    const renderDetailed = renderInput(backend.renderDetailed, toRenderResult)

    const batchThreads = backend.name === 'wasm' ? 0 : backend.threads
    const renderMany = (
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        batch: BatchOptions = {},
    ) => renderBatch(documents, batch, batchThreads, renderDetailed, lifecycle)

    const exportPages: Engine['exportPages'] = (source, { pages, signal }) =>
        lifecycle.run(signal, async (call) => {
            throwIfAborted(call)
            try {
                const work = lifecycle.track(
                    backend.exportPages(
                        pdfSourceBytes(source),
                        pageEntries(pages),
                        call,
                    ),
                )
                return arrayBufferBytes(await raceAbort(work, call))
            } catch (error) {
                return onError(error)
            }
        })

    const mergePdfs: Engine['mergePdfs'] = (sources, { signal } = {}) =>
        lifecycle.run(signal, async (call) => {
            throwIfAborted(call)
            try {
                const { files, parts } = mergeParts(sources)
                const work = lifecycle.track(
                    backend.mergePdfs(files, parts, call),
                )
                return arrayBufferBytes(await raceAbort(work, call))
            } catch (error) {
                return onError(error)
            }
        })

    const close = (): Promise<void> => lifecycle.close(() => backend.close())

    const engine: Engine = {
        backend: backend.name,
        version: backend.version,
        themeWarnings,
        threads: backend.threads,
        render: (input, renderOptions?: RenderOptions) =>
            render(input, renderOptions?.signal, renderOptions?.onProgress),
        renderDetailed: (input, renderOptions?: RenderOptions) =>
            renderDetailed(
                input,
                renderOptions?.signal,
                renderOptions?.onProgress,
            ),
        renderSync: (input, renderOptions?: RenderOptions) => {
            lifecycle.assertOpen()
            throwIfAborted(renderOptions?.signal)
            const { document, locate } = prepareSync(input)
            try {
                return arrayBufferBytes(
                    withEncodedDocument(
                        document,
                        (encoded) => backend.renderSync(encoded),
                        synchronousHandoff,
                    ),
                )
            } catch (error) {
                return rethrow(error, locate)
            }
        },
        // The overload with `stopOnError: true` narrows the results: the
        // batch throws instead of yielding a failure.
        renderMany: renderMany as Engine['renderMany'],
        renderPreview: (input, previewOptions?: PreviewOptions) =>
            renderInput(
                (document, signal, progress) =>
                    backend.renderPreview(
                        document,
                        previewOptions?.request ?? '',
                        signal,
                        progress,
                    ),
                localPreview,
            )(input, previewOptions?.signal, previewOptions?.onProgress),
        renderToStream: (input, renderOptions?: RenderOptions) =>
            pdfStream(
                (signal) => render(input, signal, renderOptions?.onProgress),
                renderOptions?.signal,
            ),
        exportPages,
        mergePdfs,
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
