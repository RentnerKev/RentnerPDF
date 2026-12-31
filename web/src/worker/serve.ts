// The worker's side of the protocol: it creates the WebAssembly engine
// from the page's `init` request and renders the encoded documents it
// receives, one after another, in the order they arrive. It never sees
// components or JSX, only bytes.
import { createWasmBackend } from '../engine/backends/wasm.ts'
import { loadDefaultFonts } from '../engine/default-fonts.ts'
import type {
    Backend,
    BackendProgress,
    BackendRenderResult,
} from '../engine/Types/backend.types.ts'
import { loadWasmBinding } from '../wasm/loader.ts'
import {
    WORKER_PROTOCOL,
    isWorkerPort,
    isWorkerRequest,
    toWorkerError,
    transferable,
} from './protocol.ts'
import type {
    WorkerEngineInit,
    WorkerReply,
    WorkerRequest,
    WorkerResponse,
} from './Types/protocol.types.ts'
import type {
    RenderWorkerEvent,
    RenderWorkerPort,
} from './Types/worker-engine.types.ts'

/** Creates the worker's engine; tests replace it. */
type OpenBackend = (init: WorkerEngineInit) => Promise<Backend>

/** The WebAssembly engine with the bundled fonts, loaded in this realm. */
async function openWasmBackend({
    settings,
    defaultFont,
    wasmModule,
    assetBaseUrl,
}: WorkerEngineInit): Promise<Backend> {
    const [binding, defaultFonts] = await Promise.all([
        loadWasmBinding(wasmModule, assetBaseUrl),
        defaultFont ? loadDefaultFonts(assetBaseUrl) : [],
    ])
    return createWasmBackend(binding, { ...settings, defaultFonts })
}

type RenderRequest = Extract<
    WorkerRequest,
    { readonly type: 'render' | 'renderMarkup' }
>

/** Renders a document or the markup of React, or what a preview shows of it. */
function renderDetailed(
    backend: Backend,
    request: RenderRequest,
    progress: BackendProgress | undefined,
): Promise<BackendRenderResult> {
    const { preview } = request
    if (request.type === 'renderMarkup')
        return preview === undefined
            ? backend.renderMarkupDetailed(request.markup, undefined, progress)
            : backend.renderMarkupPreview(
                  request.markup,
                  preview,
                  undefined,
                  progress,
              )
    return preview === undefined
        ? backend.renderDetailed(request.document, undefined, progress)
        : backend.renderPreview(request.document, preview, undefined, progress)
}

/**
 * The answer to a render request and the buffers it hands over. `progress`
 * posts the render's progress while the engine works.
 */
async function render(
    backend: Backend,
    request: RenderRequest,
    progress: BackendProgress | undefined,
): Promise<{ reply: WorkerReply; transfer: ArrayBuffer[] }> {
    const { detailed, preview } = request
    if (request.type === 'render' && !detailed && preview === undefined) {
        const pdf = transferable(
            await backend.render(request.document, undefined, progress),
        )
        return { reply: { type: 'rendered', pdf }, transfer: [pdf.buffer] }
    }
    const result = await renderDetailed(backend, request, progress)
    const pdf = transferable(result.pdf)
    return {
        reply: detailed
            ? { type: 'renderedDetailed', result: { ...result, pdf } }
            : { type: 'rendered', pdf },
        transfer: [pdf.buffer],
    }
}

/** Writes a PDF from others. */
function writePdf(
    engine: Backend,
    request: Extract<
        WorkerRequest,
        { readonly type: 'exportPages' | 'mergePdfs' | 'encryptPdf' }
    >,
): Promise<Uint8Array> {
    if (request.type === 'exportPages')
        return engine.exportPages(request.source, request.pages)
    if (request.type === 'mergePdfs')
        return engine.mergePdfs(request.sources, request.parts)
    return engine.encryptPdf(request.source, request.encryption)
}

/** Serves the protocol on `port` with the engine `open` creates. */
export function serveWorker(port: RenderWorkerPort, open: OpenBackend): void {
    let backend: Promise<Backend> | undefined
    let queue = Promise.resolve()

    function send(response: WorkerResponse, transfer: ArrayBuffer[]): void {
        port.postMessage(response, transfer)
    }

    async function answer(request: WorkerRequest): Promise<void> {
        const { id } = request
        try {
            if (request.type === 'init') {
                if (backend !== undefined) {
                    throw new Error('the render worker has an engine already')
                }
                const opening = open(request.init)
                backend = opening
                // A failed engine can be created again with a new `init`.
                const { version, themeWarnings } = await opening.catch(
                    (error: unknown) => {
                        backend = undefined
                        throw error
                    },
                )
                send(
                    {
                        type: 'ready',
                        version,
                        themeWarnings,
                        exportsPages: true,
                        readsInvoices: true,
                        encryptsPdfs: true,
                        rendersMarkup: true,
                        protocol: WORKER_PROTOCOL,
                        id,
                    },
                    [],
                )
                return
            }
            if (backend === undefined) {
                throw new Error(
                    'the render worker has no engine; create one with createWorkerEngine()',
                )
            }
            if (request.type === 'registerFont') {
                const engine = await backend
                engine.registerFont(request.font)
                send(
                    { type: 'fontRegistered', protocol: WORKER_PROTOCOL, id },
                    [],
                )
                return
            }
            if (
                request.type === 'exportPages' ||
                request.type === 'mergePdfs' ||
                request.type === 'encryptPdf'
            ) {
                const pdf = transferable(await writePdf(await backend, request))
                send({ type: 'rendered', pdf, protocol: WORKER_PROTOCOL, id }, [
                    pdf.buffer,
                ])
                return
            }
            if (request.type === 'getInvoiceFile') {
                const engine = await backend
                const found = await engine.getInvoiceFile(request.source)
                const file = found && {
                    name: found.name,
                    xml: transferable(found.xml),
                }
                send(
                    {
                        type: 'invoiceFile',
                        ...(file === undefined ? {} : { file }),
                        protocol: WORKER_PROTOCOL,
                        id,
                    },
                    file === undefined ? [] : [file.xml.buffer],
                )
                return
            }
            if (request.type === 'markupDebugPaths') {
                const engine = await backend
                send(
                    {
                        type: 'markupDebugPaths',
                        paths: engine.markupDebugPaths(request.markup),
                        protocol: WORKER_PROTOCOL,
                        id,
                    },
                    [],
                )
                return
            }
            // Posted while the engine renders; the page shows them at once.
            const progress: BackendProgress | undefined =
                request.progress === true
                    ? (stage, page, pages, fraction) => {
                          send(
                              {
                                  type: 'progress',
                                  stage,
                                  page,
                                  pages,
                                  fraction,
                                  protocol: WORKER_PROTOCOL,
                                  id,
                              },
                              [],
                          )
                      }
                    : undefined
            const { reply, transfer } = await render(
                await backend,
                request,
                progress,
            )
            send({ ...reply, protocol: WORKER_PROTOCOL, id }, transfer)
        } catch (error) {
            send(
                {
                    type: 'failed',
                    error: toWorkerError(error),
                    protocol: WORKER_PROTOCOL,
                    id,
                },
                [],
            )
        }
    }

    port.addEventListener('message', (event: RenderWorkerEvent) => {
        const { data } = event
        if (!isWorkerRequest(data)) return
        queue = queue
            .then(() => answer(data))
            .catch((error: unknown) => {
                // Posting the answer itself failed; the page cannot be told.
                console.error('RentnerPDF render worker:', error)
            })
    })
    port.start?.()
}

/**
 * Serves render requests from `createWorkerEngine()` inside a Web Worker:
 * the worker's own scope by default, or `port`. Call it once at the top
 * of the worker module.
 *
 * ```ts
 * // pdf.worker.ts
 * import { serveRenderWorker } from '@rentnerkev/pdf'
 *
 * serveRenderWorker()
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like the rest of
 * the render worker API and its protocol.
 */
export function serveRenderWorker(port?: RenderWorkerPort): void {
    const scope: unknown = port ?? globalThis
    if (port === undefined && 'window' in globalThis) {
        throw new TypeError(
            'serveRenderWorker() runs inside a Web Worker; on the page, use createWorkerEngine()',
        )
    }
    if (!isWorkerPort(scope)) {
        throw new TypeError(
            'serveRenderWorker() needs a worker scope or a MessagePort to serve',
        )
    }
    serveWorker(scope, openWasmBackend)
}
