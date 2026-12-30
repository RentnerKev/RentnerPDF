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
import { rememberAssetBase } from '../engine/engine-asset-base.ts'
import { fontBytes } from '../engine/fonts.ts'
import { ASYNC_DISPOSE, DISPOSE, EngineLifecycle } from '../engine/lifecycle.ts'
import {
    engineThemeWarnings,
    prepareEngineOptions,
    prepareInput,
} from '../engine/prepare.ts'
import {
    mergeParts,
    pageEntries,
    pdfSourceBytes,
} from '../engine/page-export.ts'
import { localPreview } from '../engine/preview.ts'
import { progressReporter, withProgressEnd } from '../engine/progress.ts'
import { documentResult } from '../engine/property-warnings.ts'
import { warningReporter } from '../engine/warning-reporter.ts'
import type { RenderInput } from '../engine/Types/engine.types.ts'
import type { InvoiceFile } from '../engine/Types/invoice-file.types.ts'
import type { RenderOptions } from '../engine/Types/render-options.types.ts'
import type {
    PdfBytes,
    RenderResult,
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

function readInvoice(reply: WorkerReply): InvoiceFile | undefined {
    if (reply.type !== 'invoiceFile') throw unexpected(reply)
    const { file } = reply
    return file && { name: file.name, xml: arrayBufferBytes(file.xml) }
}

function readResult(reply: WorkerReply, evaluated: Evaluated): RenderResult {
    if (reply.type !== 'renderedDetailed') throw unexpected(reply)
    return documentResult(evaluated)(reply.result)
}

/**
 * Evaluates and encodes `input` here, renders it in the worker and reads
 * the answer with `read`. The worker posts the progress while it renders.
 */
async function renderInWorker<T>(
    connection: WorkerConnection,
    input: RenderInput,
    signal: AbortSignal | undefined,
    options: { readonly detailed: boolean; readonly preview?: string },
    read: (reply: WorkerReply, evaluated: Evaluated) => T,
    { onProgress, debugLayout }: RenderOptions,
): Promise<T> {
    throwIfAborted(signal)
    const reporter = progressReporter(onProgress, signal)
    const evaluated = await prepareInput(input, signal)
    const { locate } = evaluated
    const document = withDebugLayout(evaluated.document, debugLayout)
    throwIfAborted(signal)
    try {
        const transfer: ArrayBuffer[] = []
        const encode = prepareDocumentEncoding(document, transfer)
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
                    reporter?.report,
                )
                .then((reply) => read(reply, evaluated)),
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
export function createWorkerEngine(
    options: WorkerEngineOptions = {},
): Promise<WorkerEngine> {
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
        const reply = await connection.request(() => [
            {
                type: 'init',
                init: {
                    settings: prepared.settings,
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
            if (!known) {
                throw new Error(
                    `the render worker has version ${version}, which cannot ${task}: update its script`,
                )
            }
            return read(await connected.request(() => request, signal))
        } catch (error) {
            throw toRentnerPdfError(error)
        }
    }
    function writeInWorker(
        signal: AbortSignal,
        task: string,
        prepare: WorkerRequestFactory,
    ): Promise<PdfBytes> {
        return askWorker(
            signal,
            { known: exportsPages, task },
            prepare,
            readPdf,
        )
    }

    /** The options of a render with those of the engine that it leaves out. */
    function withDefaults(own: RenderOptions): RenderOptions {
        return { ...own, debugLayout: own.debugLayout ?? debugLayout }
    }

    function renderResult(
        input: RenderInput,
        renderOptions: RenderOptions,
        preview?: string,
    ): Promise<RenderResult> {
        return lifecycle.run(renderOptions.signal, (call) =>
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
            ),
        )
    }

    /** The PDF, or what a live preview shows for the request `preview`. */
    async function renderPdf(
        input: RenderInput,
        renderOptions: RenderOptions,
        preview?: string,
    ): Promise<PdfBytes> {
        const listener = report(renderOptions.onWarning)
        if (listener === undefined) {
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
            preview,
        )
        listener(warnings)
        return pdf
    }

    return {
        backend: 'wasm',
        version,
        themeWarnings,
        render: (input, renderOptions = {}) => renderPdf(input, renderOptions),
        renderDetailed: async (input, renderOptions = {}) => {
            const listener = report(renderOptions.onWarning, true)
            const result = await renderResult(input, renderOptions)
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
        exportPages: (source, { pages, signal }) =>
            lifecycle.run(signal, (call) =>
                writeInWorker(call, 'export pages', () => {
                    const entries = pageEntries(pages)
                    // Copied at the call and transferred, like a font.
                    const bytes = new Uint8Array(pdfSourceBytes(source))
                    return [
                        { type: 'exportPages', source: bytes, pages: entries },
                        [bytes.buffer],
                    ]
                }),
            ),
        mergePdfs: (sources, { signal } = {}) =>
            lifecycle.run(signal, (call) =>
                writeInWorker(call, 'merge PDFs', () => {
                    const { files, parts } = mergeParts(sources)
                    const copies = files.map((file) => new Uint8Array(file))
                    return [
                        { type: 'mergePdfs', sources: copies, parts },
                        copies.map(({ buffer }) => buffer),
                    ]
                }),
            ),
        getInvoiceFile: (source, { signal } = {}) =>
            lifecycle.run(signal, (call) =>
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
            ),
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
}
