import type { DocumentInput, PdfSource } from '../ir/Types/input.types.ts'
import { invoiceScope } from '../jsx/evaluate.ts'
import type { Evaluated } from '../jsx/Types/evaluate.types.ts'
import { raceAbort, throwIfAborted } from './abort.ts'
import { arrayBufferBytes } from './array-buffer-bytes.ts'
import { loadBackend } from './backend.ts'
import { withDebugLayout } from './debug-layout.ts'
import { loadDefaultFonts } from './default-fonts.ts'
import { withEncodedDocument } from './encode.ts'
import {
    backendEncryption,
    beforeEncryption,
    checkEncryptable,
    encryptResult,
} from './encryption.ts'
import { rememberAssetBase } from './engine-asset-base.ts'
import { toRentnerPdfError } from './errors.ts'
import { readFonts } from './font-files.ts'
import { fontBytes } from './fonts.ts'
import { ASYNC_DISPOSE, DISPOSE, EngineLifecycle } from './lifecycle.ts'
import { registerBackend } from './markup.ts'
import { optionWarnings, unknownOptions } from './option-names.ts'
import { mergeParts, pageEntries, pdfSourceBytes } from './page-export.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput as prepare,
    prepareInputSync as prepareSync,
} from './prepare.ts'
import { localPreview } from './preview.ts'
import { progressReporter, withProgressEnd } from './progress.ts'
import { documentResult } from './property-warnings.ts'
import { renderBatch } from './render-many.ts'
import { withWarnings } from './render-result.ts'
import { pdfStream } from './render-stream.ts'
import type {
    Backend,
    BackendEncryption,
    BackendProgress,
    EncodedDocument,
} from './Types/backend.types.ts'
import type {
    Engine,
    EngineOptions,
    RenderInput,
} from './Types/engine.types.ts'
import type { SourceLocator } from './Types/errors.types.ts'
import type { GetInvoiceFileOptions } from './Types/invoice-file.types.ts'
import type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
} from './Types/page-export.types.ts'
import type {
    BatchOptions,
    PreviewOptions,
    RenderOptions,
    RenderProgress,
} from './Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from './Types/render-result.types.ts'
import type { WarningReporter } from './Types/warning-reporter.types.ts'
import { warningReporter } from './warning-reporter.ts'

function rethrow(error: unknown, locate?: SourceLocator): never {
    throw toRentnerPdfError(error, locate)
}

/**
 * Passes the warnings of a render to `listener` before its result, after those
 * about its options.
 */
async function reported(
    rendering: Promise<RenderResult>,
    listener: ReturnType<WarningReporter>,
    unknown: readonly RenderWarning[],
): Promise<RenderResult> {
    const result = withWarnings(await rendering, unknown)
    listener?.(result.warnings)
    return result
}

/** Like {@link reported}, for the methods that return only the PDF. */
async function reportedPdf(
    rendering: Promise<RenderResult>,
    listener: ReturnType<WarningReporter>,
    unknown: readonly RenderWarning[],
): Promise<PdfBytes> {
    return (await reported(rendering, listener, unknown)).pdf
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
    const report = warningReporter(options.onWarning)
    const aboutOptions = [
        ...optionWarnings('createEngine()', options),
        ...optionWarnings('`cache`', options.cache),
    ]
    report(undefined)?.(aboutOptions)
    const { debugLayout } = options
    rememberAssetBase(prepared.assetBaseUrl)
    const lifecycle = new EngineLifecycle()
    const loadingBackend = loadBackend(options.backend ?? 'auto', {
        module: options.wasmModule,
        assetBaseUrl: prepared.assetBaseUrl,
    })
    const loadingFonts = Promise.all([
        readFonts(prepared.fonts),
        prepared.defaultFont ? loadDefaultFonts(prepared.assetBaseUrl) : [],
    ])
    let backend: Backend
    try {
        const [[fonts, defaultFonts], createBackend] = await Promise.all([
            loadingFonts,
            loadingBackend,
        ])
        backend = createBackend(
            { ...prepared.settings, fonts, defaultFonts },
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

    // `close()` waits for the validations that still run.
    const { validateXmlInvoice } = backend
    const validate =
        validateXmlInvoice &&
        ((...xml: Parameters<typeof validateXmlInvoice>) =>
            lifecycle.track(validateXmlInvoice(...xml)))

    const synchronousHandoff = backend.name === 'native'
    const closeSignal = lifecycle.closeSignal
    function onError(error: unknown, locate?: SourceLocator): never {
        throwIfAborted(closeSignal)
        return rethrow(error, locate)
    }

    /**
     * Reads the result of `work`. The callbacks that wait for the engine are
     * created here, because they keep everything in their scope in memory
     * during the render: they must not see the input or its document. The
     * usual call creates none. `signal` is the signal of a call that has one
     * of its own.
     */
    function settle<T, R>(
        work: Promise<T>,
        read: (result: T) => R,
        locate: SourceLocator | undefined,
        signal: AbortSignal | undefined,
    ): Promise<R> {
        if (signal !== undefined) {
            return raceAbort(work, signal)
                .then(read)
                .catch((error: unknown) => rethrow(error, locate))
        }
        // Chain directly instead of attaching to long-lived closeSignal:
        // native cancels via closeToken and WASM settles synchronously.
        return work.then(
            read,
            locate === undefined
                ? onError
                : (error: unknown) => onError(error, locate),
        )
    }

    /** `read` for a call that `close()` can end before it is read. */
    function whileOpen<T, R>(read: (result: T) => R): (result: T) => R {
        return (result) => {
            throwIfAborted(closeSignal)
            return read(result)
        }
    }

    function renderInput<T, R>(
        renderEncoded: (
            document: EncodedDocument,
            signal: AbortSignal,
            progress: BackendProgress | undefined,
        ) => Promise<T>,
        readerOf: (evaluated: Evaluated) => (result: T) => R,
        check?: (document: DocumentInput) => void,
    ): (
        input: RenderInput,
        signal: AbortSignal | undefined,
        onProgress?: (progress: RenderProgress) => void,
        showLayout?: boolean,
    ) => Promise<R> {
        return (
            input: RenderInput,
            signal: AbortSignal | undefined,
            onProgress?: (progress: RenderProgress) => void,
            showLayout: boolean | undefined = debugLayout,
        ): Promise<R> =>
            lifecycle.run(signal, async (call) => {
                throwIfAborted(call)
                const reporter = progressReporter(onProgress, call)
                const evaluated = await prepare(
                    input,
                    call,
                    validate &&
                        invoiceScope({ sync: false, validate, signal: call }),
                )
                const { locate } = evaluated
                const document = withDebugLayout(evaluated.document, showLayout)
                throwIfAborted(call)
                let work: Promise<T>
                try {
                    check?.(document)
                    // The engine's last update comes before its result; a
                    // callback that threw fails the render now.
                    work = withProgressEnd(
                        lifecycle.track(
                            withEncodedDocument(
                                document,
                                (encoded) =>
                                    renderEncoded(
                                        encoded,
                                        call,
                                        reporter?.report,
                                    ),
                                synchronousHandoff,
                            ),
                        ),
                        reporter,
                    )
                } catch (error) {
                    return rethrow(error, locate)
                }
                return settle(work, readerOf(evaluated), locate, signal && call)
            })
    }

    const readPdf = whileOpen(arrayBufferBytes)
    const render = renderInput(backend.render, () => readPdf)
    function detailedReader(evaluated: Evaluated) {
        return whileOpen(documentResult(evaluated))
    }
    const renderOpen = renderInput(backend.renderDetailed, detailedReader)

    function renderDetailed(
        input: RenderInput,
        signal: AbortSignal | undefined,
        onProgress: RenderOptions['onProgress'],
        encryption: BackendEncryption | undefined,
        showLayout?: boolean,
    ): Promise<RenderResult> {
        if (encryption === undefined)
            return renderOpen(input, signal, onProgress, showLayout)
        return renderInput(
            (document, call, progress) =>
                encryptResult(
                    backend.renderDetailed(
                        document,
                        call,
                        beforeEncryption(progress),
                    ),
                    backend,
                    encryption,
                    call,
                ),
            detailedReader,
            checkEncryptable,
        )(input, signal, onProgress, showLayout)
    }

    // The next three return a promise instead of waiting for it: a function
    // that waits keeps its parameters, and with them the input, in memory.
    async function renderReported(
        input: RenderInput,
        renderOptions: RenderOptions = {},
    ): Promise<PdfBytes> {
        const {
            signal,
            onProgress,
            onWarning,
            debugLayout: own,
            encryption,
        } = renderOptions
        const unknown = optionWarnings('a render', renderOptions)
        const listener = report(onWarning)
        return reportedPdf(
            renderDetailed(
                input,
                signal,
                onProgress,
                backendEncryption(encryption),
                own,
            ),
            listener,
            unknown,
        )
    }
    const isReported = report(undefined) !== undefined

    function renderPdf(
        input: RenderInput,
        renderOptions?: RenderOptions,
    ): Promise<PdfBytes> {
        return isReported ||
            renderOptions?.onWarning !== undefined ||
            renderOptions?.encryption !== undefined ||
            unknownOptions('a render', renderOptions).length > 0
            ? renderReported(input, renderOptions)
            : render(
                  input,
                  renderOptions?.signal,
                  renderOptions?.onProgress,
                  renderOptions?.debugLayout,
              )
    }

    async function renderResult(
        input: RenderInput,
        renderOptions: RenderOptions = {},
    ): Promise<RenderResult> {
        const {
            signal,
            onProgress,
            onWarning,
            debugLayout: own,
            encryption,
        } = renderOptions
        const unknown = optionWarnings('a render', renderOptions)
        const listener = report(onWarning, true)
        const rendering = renderDetailed(
            input,
            signal,
            onProgress,
            backendEncryption(encryption),
            own,
        )
        return listener === undefined && unknown.length === 0
            ? rendering
            : reported(rendering, listener, unknown)
    }

    function renderSync(
        input: RenderInput,
        renderOptions: RenderOptions = {},
    ): PdfBytes {
        const {
            signal,
            onWarning,
            debugLayout: own,
            encryption,
        } = renderOptions
        const unknown = optionWarnings('a render', renderOptions)
        lifecycle.assertOpen()
        throwIfAborted(signal)
        const listener = report(onWarning)
        const settings = backendEncryption(encryption)
        const evaluated = prepareSync(input)
        function encoded<T>(run: (document: EncodedDocument) => T): T {
            try {
                if (settings !== undefined) checkEncryptable(evaluated.document)
                return withEncodedDocument(
                    withDebugLayout(evaluated.document, own ?? debugLayout),
                    run,
                    synchronousHandoff,
                )
            } catch (error) {
                return rethrow(error, evaluated.locate)
            }
        }
        function finished(pdf: Uint8Array): PdfBytes {
            if (settings === undefined) return arrayBufferBytes(pdf)
            try {
                return arrayBufferBytes(backend.encryptPdfSync(pdf, settings))
            } catch (error) {
                return rethrow(error, evaluated.locate)
            }
        }
        if (listener === undefined) {
            return finished(encoded(backend.renderSync))
        }
        const { pdf, warnings } = withWarnings(
            documentResult(evaluated)(encoded(backend.renderDetailedSync)),
            unknown,
        )
        const result = finished(pdf)
        listener(warnings)
        return result
    }

    async function renderPreview(
        input: RenderInput,
        previewOptions: PreviewOptions = {},
    ): Promise<PdfBytes> {
        const {
            signal,
            onProgress,
            onWarning,
            debugLayout: own,
            request = '',
        } = previewOptions
        const unknown = optionWarnings('renderPreview()', previewOptions)
        const listener = report(onWarning)
        const renderFor = renderInput(
            (document, call, progress) =>
                backend.renderPreview(document, request, call, progress),
            detailedReader,
        )
        return reportedPdf(
            renderFor(input, signal, onProgress, own),
            listener,
            unknown,
        ).then(localPreview)
    }

    const batchThreads = backend.name === 'wasm' ? 0 : backend.threads
    function renderMany(
        documents: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        batch: BatchOptions = {},
    ) {
        return renderBatch(
            documents,
            batch,
            batchThreads,
            renderDetailed,
            lifecycle,
            report,
        )
    }

    /**
     * Runs the backend's work on existing PDFs that `start` begins, which
     * also checks the input, and reads its result with `read`.
     */
    function withPdfs<T, R>(
        signal: AbortSignal | undefined,
        start: (call: AbortSignal) => Promise<T>,
        read: (result: T) => R,
    ): Promise<R> {
        return lifecycle.run(signal, async (call) => {
            throwIfAborted(call)
            try {
                const work = lifecycle.track(start(call))
                return read(await raceAbort(work, call))
            } catch (error) {
                return onError(error)
            }
        })
    }

    /** Writes a PDF from others with `start` and encrypts it if asked for. */
    async function writePdf(
        taker: 'exportPages()' | 'mergePdfs()',
        writing: MergePdfsOptions,
        start: (call: AbortSignal) => Promise<Uint8Array>,
    ): Promise<PdfBytes> {
        const { signal, encryption } = writing
        const unknown = optionWarnings(taker, writing)
        report(undefined)?.(unknown)
        const settings = backendEncryption(encryption)
        return withPdfs(
            signal,
            settings === undefined
                ? start
                : async (call) => {
                      const pdf = await start(call)
                      throwIfAborted(call)
                      return backend.encryptPdf(pdf, settings, call)
                  },
            arrayBufferBytes,
        )
    }

    function exportPages(source: PdfSource, exporting: ExportPagesOptions) {
        return writePdf('exportPages()', exporting, (call) =>
            backend.exportPages(
                pdfSourceBytes(source),
                pageEntries(exporting.pages),
                call,
            ),
        )
    }

    function mergePdfs(
        sources: readonly MergeSource[],
        merging: MergePdfsOptions = {},
    ) {
        return writePdf('mergePdfs()', merging, (call) => {
            const { files, parts } = mergeParts(sources)
            return backend.mergePdfs(files, parts, call)
        })
    }

    async function getInvoiceFile(
        source: PdfSource,
        reading: GetInvoiceFileOptions = {},
    ) {
        const unknown = optionWarnings('getInvoiceFile()', reading)
        report(undefined)?.(unknown)
        return withPdfs(
            reading.signal,
            (call) => backend.getInvoiceFile(pdfSourceBytes(source), call),
            (file) =>
                file && { name: file.name, xml: arrayBufferBytes(file.xml) },
        )
    }

    function close(): Promise<void> {
        return lifecycle.close(() => backend.close())
    }

    const engine: Engine = {
        backend: backend.name,
        version: backend.version,
        themeWarnings,
        threads: backend.threads,
        render: renderPdf,
        renderDetailed: renderResult,
        renderSync,
        // The overload with `stopOnError: true` narrows the results: the
        // batch throws instead of yielding a failure.
        renderMany: renderMany as Engine['renderMany'],
        renderPreview,
        renderToStream: (input, renderOptions?: RenderOptions) =>
            pdfStream(
                (signal) => renderPdf(input, { ...renderOptions, signal }),
                renderOptions?.signal,
            ),
        exportPages,
        mergePdfs,
        getInvoiceFile,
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
    registerBackend(engine, {
        backend,
        lifecycle,
        validate,
        report,
        debugLayout,
    })
    return engine
}
