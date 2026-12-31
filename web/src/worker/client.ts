// `createWorkerEngine`: the familiar render API on the page, with the
// WebAssembly engine in a Web Worker (concurrency model in 04 –
// Architecture). Components run on the page, because elements hold
// functions; their IR is encoded here and crosses as bytes. Errors come
// back in the engine's format and get their code, IR path and JSX source
// here, where the source locator of the evaluation lives.
import { RentnerPdfError, toRentnerPdfError } from '../engine/errors.ts'
import { throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { resolveLocationUrl } from '../engine/asset-base.ts'
import { prepareDocumentEncoding } from '../engine/encode.ts'
import { withDebugLayout } from '../engine/debug-layout.ts'
import {
    backendEncryption,
    beforeEncryption,
    checkEncryptable,
} from '../engine/encryption.ts'
import { rememberAssetBase } from '../engine/engine-asset-base.ts'
import { hasAllFonts, readFonts } from '../engine/font-files.ts'
import { fontBytes } from '../engine/fonts.ts'
import { registerBackend } from '../engine/markup.ts'
import { ASYNC_DISPOSE, DISPOSE, EngineLifecycle } from '../engine/lifecycle.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput,
} from '../engine/prepare.ts'
import { optionWarnings } from '../engine/option-names.ts'
import {
    mergeParts,
    pageEntries,
    pdfSourceBytes,
} from '../engine/page-export.ts'
import { localPreview } from '../engine/preview.ts'
import { progressReporter, withProgressEnd } from '../engine/progress.ts'
import { documentResult } from '../engine/property-warnings.ts'
import { withWarnings } from '../engine/render-result.ts'
import { warningReporter } from '../engine/warning-reporter.ts'
import type { RenderInput } from '../engine/Types/engine.types.ts'
import type {
    BackendEncryption,
    BackendProgress,
    BackendRenderResult,
    EncodedMarkup,
} from '../engine/Types/backend.types.ts'
import type { InvoiceFile } from '../engine/Types/invoice-file.types.ts'
import type { OptionTaker } from '../engine/Types/option-names.types.ts'
import type { MergePdfsOptions } from '../engine/Types/page-export.types.ts'
import type { RenderOptions } from '../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
    RenderWarning,
} from '../engine/Types/render-result.types.ts'
import type { WarningReporter } from '../engine/Types/warning-reporter.types.ts'
import type { Evaluated } from '../jsx/Types/evaluate.types.ts'
import { connectWorker } from './connection.ts'
import { startPackageWorker } from './package-worker.ts'
import type {
    StartedWorker,
    WorkerConnection,
    WorkerRequestFactory,
} from './Types/connection.types.ts'
import type { WorkerReply } from './Types/protocol.types.ts'
import type {
    RenderWorkerPort,
    WorkerEngine,
    WorkerEngineOptions,
} from './Types/worker-engine.types.ts'

function unexpected(reply: WorkerReply): TypeError {
    return new TypeError(
        `unexpected answer from the render worker: ${reply.type}`,
    )
}

function stop(worker: RenderWorkerPort | undefined): void {
    if (worker?.terminate !== undefined) worker.terminate()
    else worker?.close?.()
}

function readPdf(reply: WorkerReply): PdfBytes {
    if (reply.type !== 'rendered') throw unexpected(reply)
    return arrayBufferBytes(reply.pdf)
}

function readBackendResult(reply: WorkerReply): BackendRenderResult {
    if (reply.type !== 'renderedDetailed') throw unexpected(reply)
    return reply.result
}

function readInvoice(reply: WorkerReply): InvoiceFile | undefined {
    if (reply.type !== 'invoiceFile') throw unexpected(reply)
    const { file } = reply
    return file && { name: file.name, xml: arrayBufferBytes(file.xml) }
}

function readResult(reply: WorkerReply, evaluated: Evaluated): RenderResult {
    return documentResult(evaluated)(readBackendResult(reply))
}

/**
 * Evaluates and encodes `input` here, renders it in the worker and reads
 * the answer with `read`. The worker posts the progress while it renders.
 * `encrypt` encrypts the result afterwards.
 */
async function renderInWorker<T>(
    connection: WorkerConnection,
    input: RenderInput,
    signal: AbortSignal | undefined,
    options: { readonly detailed: boolean; readonly preview?: string },
    read: (reply: WorkerReply, evaluated: Evaluated) => T,
    { onProgress, debugLayout }: RenderOptions,
    encrypt?: (result: T) => Promise<T>,
): Promise<T> {
    throwIfAborted(signal)
    const reporter = progressReporter(onProgress, signal)
    const evaluated = await prepareInput(input, signal)
    const { locate } = evaluated
    const document = withDebugLayout(evaluated.document, debugLayout)
    throwIfAborted(signal)
    try {
        if (encrypt !== undefined) checkEncryptable(document)
        const transfer: ArrayBuffer[] = []
        const encode = prepareDocumentEncoding(document, transfer)
        const report = reporter?.report
        const result = await withProgressEnd(
            connection
                .request(
                    () => [
                        {
                            type: 'render',
                            ...options,
                            document: encode(),
                            ...(reporter === undefined
                                ? {}
                                : { progress: true }),
                        },
                        transfer,
                    ],
                    signal,
                    encrypt === undefined ? report : beforeEncryption(report),
                )
                .then((reply) => read(reply, evaluated))
                .then(encrypt),
            reporter,
        )
        // The `done` reported here, for a worker that posts no progress,
        // may have aborted the render.
        throwIfAborted(signal)
        return result
    } catch (error) {
        throw toRentnerPdfError(error, locate)
    }
}

/**
 * Creates an engine that renders in a Web Worker, so the page stays
 * responsive; reuse it for every render. The worker loads the WebAssembly
 * engine and the fonts once. `usePdf()` and `<PdfPreview>` start one
 * themselves, with the options of `configurePdf()`.
 *
 * ```ts
 * const engine = await createWorkerEngine({ fonts: [inter] })
 * const pdf = await engine.render(<Invoice invoice={invoice} />, { signal })
 * ```
 *
 * The worker comes with the package. `worker` takes your own, which calls
 * `serveRenderWorker()`.
 *
 * @experimental Exempt from SemVer in 1.x until promoted: the render
 * worker API and its protocol may change in a minor release.
 */
export async function createWorkerEngine(
    options: WorkerEngineOptions = {},
): Promise<WorkerEngine> {
    try {
        const unknown = [
            ...optionWarnings('createWorkerEngine()', options),
            ...optionWarnings('`cache`', options.cache),
        ]
        warningReporter(options.onWarning)(undefined)?.(unknown)
    } catch (error) {
        stop(options.worker)
        throw error
    }
    return openWorkerEngine(options)
}

/** Creates the engine; `onBroken` hears of a worker that is of no more use. */
export async function openWorkerEngine(
    { worker, wasmModule, ...options }: WorkerEngineOptions,
    onBroken?: () => void,
): Promise<WorkerEngine> {
    let port = worker
    let connection: WorkerConnection | undefined
    let version: string
    let exportsPages: boolean
    let readsInvoices: boolean
    let encryptsPdfs: boolean
    let rendersMarkup: boolean
    let themeWarnings: WorkerEngine['themeWarnings']
    let report: WarningReporter
    try {
        report = warningReporter(options.onWarning)
        const prepared = prepareEngineOptions(options)
        rememberAssetBase(prepared.assetBaseUrl)
        const started: StartedWorker =
            worker === undefined
                ? startPackageWorker(prepared.assetBaseUrl)
                : { port: worker }
        const { files, missing } = started
        port = started.port
        connection = connectWorker(port, { missing, onBroken })
        // The worker loads its script meanwhile.
        const fonts = hasAllFonts(prepared.fonts)
            ? prepared.fonts
            : await readFonts(prepared.fonts)
        const reply = await connection.request(() => [
            {
                type: 'init',
                init: {
                    settings: { ...prepared.settings, fonts },
                    defaultFont: prepared.defaultFont,
                    ...(prepared.assetBaseUrl === undefined
                        ? {}
                        : { assetBaseUrl: prepared.assetBaseUrl }),
                    // A relative URL resolves against the page, as it
                    // does for `createEngine`, not against the worker.
                    ...(wasmModule === undefined
                        ? {}
                        : {
                              wasmModule:
                                  wasmModule instanceof URL
                                      ? wasmModule.href
                                      : typeof wasmModule === 'string'
                                        ? resolveLocationUrl(wasmModule)
                                        : wasmModule,
                          }),
                    ...(files === undefined ? {} : { files }),
                },
            },
            [],
        ])
        if (reply.type !== 'ready') throw unexpected(reply)
        version = reply.version
        exportsPages = reply.exportsPages === true
        readsInvoices = reply.readsInvoices === true
        encryptsPdfs = reply.encryptsPdfs === true
        rendersMarkup = reply.rendersMarkup === true
        themeWarnings = engineThemeWarnings(
            prepared.themeWarnings,
            reply.themeWarnings,
        )
    } catch (error) {
        connection?.close(error)
        stop(port)
        throw toRentnerPdfError(error)
    }
    const connected = connection
    const { debugLayout } = options

    // Requests are not tracked: closing cancels them (their signals) and
    // stops the worker at once instead of waiting for its answer.
    const lifecycle = new EngineLifecycle()
    function close(): Promise<void> {
        return lifecycle.close(() => {
            connected.close(
                new RentnerPdfError('ENGINE_CLOSED', 'the engine was closed'),
            )
            stop(port)
        })
    }

    /**
     * Has the worker read PDFs or write one from others; `prepare` copies
     * them. A worker that does not know the request fails it at once.
     */
    async function askWorker<T>(
        signal: AbortSignal,
        { known, task }: { readonly known: boolean; readonly task: string },
        prepare: WorkerRequestFactory,
        read: (reply: WorkerReply) => T,
    ): Promise<T> {
        throwIfAborted(signal)
        try {
            const request = prepare()
            requireWorker(known, task)
            return read(await connected.request(() => request, signal))
        } catch (error) {
            throw toRentnerPdfError(error)
        }
    }
    function requireWorker(known: boolean, task: string): void {
        if (known) return
        throw new Error(
            `the render worker has version ${version}, which cannot ${task}: update its script`,
        )
    }

    /** `encryption` checked, for a worker that can encrypt. */
    function workerEncryption(
        encryption: RenderOptions['encryption'],
    ): BackendEncryption | undefined {
        const settings = backendEncryption(encryption)
        if (settings !== undefined) requireWorker(encryptsPdfs, 'encrypt PDFs')
        return settings
    }
    function encryptInWorker(
        signal: AbortSignal,
        pdf: PdfBytes,
        encryption: BackendEncryption,
    ): Promise<PdfBytes> {
        return askWorker(
            signal,
            { known: encryptsPdfs, task: 'encrypt PDFs' },
            () => [
                { type: 'encryptPdf', source: pdf, encryption },
                [pdf.buffer],
            ],
            readPdf,
        )
    }

    /**
     * Renders what React wrote on the page. The assets are copied at the call
     * and transferred, like those of other documents.
     */
    async function renderMarkup(
        { markup, assets, channel }: EncodedMarkup,
        signal: AbortSignal | undefined,
        progress: BackendProgress | undefined,
        preview?: string,
    ): Promise<BackendRenderResult> {
        requireWorker(rendersMarkup, 'render React components')
        const copies = assets.map((asset) => new Uint8Array(asset))
        return readBackendResult(
            await connected.request(
                () => [
                    {
                        type: 'renderMarkup',
                        detailed: true,
                        ...(preview === undefined ? {} : { preview }),
                        markup: {
                            markup,
                            assets: copies,
                            ...(channel === undefined ? {} : { channel }),
                        },
                        ...(progress === undefined ? {} : { progress: true }),
                    },
                    copies.map(({ buffer }) => buffer),
                ],
                signal,
                progress,
            ),
        )
    }

    /** The options of a render with those of the engine that it leaves out. */
    function withDefaults(own: RenderOptions): RenderOptions {
        return { ...own, debugLayout: own.debugLayout ?? debugLayout }
    }

    /** Has the worker write a PDF from others and encrypt it if asked for. */
    async function writeInWorker(
        taker: OptionTaker,
        writing: MergePdfsOptions,
        task: string,
        prepare: WorkerRequestFactory,
    ): Promise<PdfBytes> {
        const { signal, encryption } = writing
        const unknown = optionWarnings(taker, writing)
        report(undefined)?.(unknown)
        const settings = workerEncryption(encryption)
        return lifecycle.run(signal, async (call) => {
            const pdf = await askWorker(
                call,
                { known: exportsPages, task },
                prepare,
                readPdf,
            )
            return settings === undefined
                ? pdf
                : encryptInWorker(call, pdf, settings)
        })
    }

    async function renderResult(
        input: RenderInput,
        renderOptions: RenderOptions,
        unknown: readonly RenderWarning[],
        preview?: string,
    ): Promise<RenderResult> {
        const settings = workerEncryption(renderOptions.encryption)
        const result = await lifecycle.run(renderOptions.signal, (call) =>
            renderInWorker(
                connected,
                input,
                call,
                {
                    detailed: true,
                    ...(preview === undefined ? {} : { preview }),
                },
                readResult,
                withDefaults(renderOptions),
                settings &&
                    (async (finished) => ({
                        ...finished,
                        pdf: await encryptInWorker(
                            call,
                            finished.pdf,
                            settings,
                        ),
                    })),
            ),
        )
        return withWarnings(result, unknown)
    }

    /** The PDF, or what a live preview shows for the request `preview`. */
    async function renderPdf(
        input: RenderInput,
        renderOptions: RenderOptions,
        preview?: string,
    ): Promise<PdfBytes> {
        const unknown = optionWarnings(
            preview === undefined ? 'a render' : 'renderPreview()',
            renderOptions,
        )
        const listener = report(renderOptions.onWarning)
        if (listener === undefined && renderOptions.encryption === undefined) {
            return lifecycle.run(renderOptions.signal, (call) =>
                renderInWorker(
                    connected,
                    input,
                    call,
                    {
                        detailed: false,
                        ...(preview === undefined ? {} : { preview }),
                    },
                    readPdf,
                    withDefaults(renderOptions),
                ),
            )
        }
        const { pdf, warnings } = await renderResult(
            input,
            renderOptions,
            unknown,
            preview,
        )
        listener?.(warnings)
        return pdf
    }

    const engine: WorkerEngine = {
        backend: 'wasm',
        version,
        themeWarnings,
        render: (input, renderOptions = {}) => renderPdf(input, renderOptions),
        renderDetailed: async (input, renderOptions = {}) => {
            const listener = report(renderOptions.onWarning, true)
            const result = await renderResult(
                input,
                renderOptions,
                optionWarnings('a render', renderOptions),
            )
            listener?.(result.warnings)
            return result
        },
        renderPreview: async (input, previewOptions = {}) =>
            localPreview(
                await renderPdf(
                    input,
                    previewOptions,
                    previewOptions.request ?? '',
                ),
            ),
        exportPages: (source, exportOptions) =>
            writeInWorker(
                'exportPages()',
                exportOptions,
                'export pages',
                () => {
                    const entries = pageEntries(exportOptions.pages)
                    // Copied at the call and transferred, like a font.
                    const bytes = new Uint8Array(pdfSourceBytes(source))
                    return [
                        { type: 'exportPages', source: bytes, pages: entries },
                        [bytes.buffer],
                    ]
                },
            ),
        mergePdfs: (sources, mergeOptions = {}) =>
            writeInWorker('mergePdfs()', mergeOptions, 'merge PDFs', () => {
                const { files, parts } = mergeParts(sources)
                const copies = files.map((file) => new Uint8Array(file))
                return [
                    { type: 'mergePdfs', sources: copies, parts },
                    copies.map(({ buffer }) => buffer),
                ]
            }),
        getInvoiceFile: async (source, reading = {}) => {
            const unknown = optionWarnings('getInvoiceFile()', reading)
            report(undefined)?.(unknown)
            return lifecycle.run(reading.signal, (call) =>
                askWorker(
                    call,
                    { known: readsInvoices, task: 'read invoice files' },
                    () => {
                        // Copied at the call and transferred, like a font.
                        const bytes = new Uint8Array(pdfSourceBytes(source))
                        return [
                            { type: 'getInvoiceFile', source: bytes },
                            [bytes.buffer],
                        ]
                    },
                    readInvoice,
                ),
            )
        },
        // Queued before it returns, so it takes its turn before every
        // render called after it.
        registerFont: (font) =>
            lifecycle.run(undefined, async (signal) => {
                try {
                    // Copied at the call, so the request sends the font as
                    // it was even if it waits; the copy is transferred.
                    const bytes = new Uint8Array(fontBytes(font, 'font'))
                    const reply = await connected.request(
                        () => [
                            { type: 'registerFont', font: bytes },
                            [bytes.buffer],
                        ],
                        signal,
                    )
                    if (reply.type !== 'fontRegistered') throw unexpected(reply)
                } catch (error) {
                    throw toRentnerPdfError(error)
                }
            }),
        close,
        [DISPOSE]: () => {
            void close()
        },
        [ASYNC_DISPOSE]: close,
    }
    // `usePdf()` and the components beside it render the markup of React with
    // the same worker and lifecycle.
    registerBackend(engine, {
        backend: {
            renderMarkup: async (rendered, signal, progress) =>
                (await renderMarkup(rendered, signal, progress)).pdf,
            renderMarkupDetailed: renderMarkup,
            renderMarkupPreview: (rendered, request, signal, progress) =>
                renderMarkup(rendered, signal, progress, request),
            markupDebugPaths: async (markup, signal) => {
                const reply = await connected.request(
                    () => [{ type: 'markupDebugPaths', markup }, []],
                    signal,
                )
                if (reply.type !== 'markupDebugPaths') throw unexpected(reply)
                return reply.paths
            },
            encryptPdf: (source, encryption, signal) =>
                encryptInWorker(
                    signal ?? lifecycle.closeSignal,
                    arrayBufferBytes(source),
                    encryption,
                ),
        },
        lifecycle,
        validate: undefined,
        report,
        debugLayout,
    })
    return engine
}
