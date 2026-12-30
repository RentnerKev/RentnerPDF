// Test doubles for the worker protocol: a backend that records what it
// receives, a worker served over a MessageChannel in this thread, and a
// port that records posted messages without a worker behind it.
import { engineError } from '../../engine/errors.ts'
import type {
    Backend,
    BackendProgress,
    BackendRenderResult,
    EncodedDocument,
} from '../../engine/Types/backend.types.ts'
import { serveWorker } from '../../worker/serve.ts'
import type { WorkerEngineInit } from '../../worker/Types/protocol.types.ts'
import type {
    RenderWorkerEvent,
    RenderWorkerPort,
} from '../../worker/Types/worker-engine.types.ts'

export function pdfOf(text: string): Uint8Array<ArrayBuffer> {
    return new TextEncoder().encode(`%PDF-${text}`)
}

/** What a fake backend saw. */
export interface BackendLog {
    readonly inits: WorkerEngineInit[]
    readonly documents: EncodedDocument[]
    /** The PDFs it returned, to check that they were transferred. */
    readonly returned: Uint8Array[]
    /** Fonts registered after the engine was created. */
    readonly fonts: Uint8Array[]
}

export interface FakeBackendOptions {
    /**
     * Renders the document; defaults to a PDF with its IR as text and no
     * progress, like a worker of an older version.
     */
    readonly render?: (
        document: EncodedDocument,
        progress: BackendProgress | undefined,
    ) => BackendRenderResult | Promise<BackendRenderResult>
    readonly themeWarnings?: Backend['themeWarnings']
}

function irText(document: EncodedDocument): string {
    return new TextDecoder().decode(document.ir)
}

function unused(): never {
    throw new Error('not used by the worker')
}

/** A backend that renders documents to `%PDF-<IR JSON>` and logs them. */
export function fakeBackend(
    log: BackendLog,
    { render, themeWarnings = [] }: FakeBackendOptions = {},
): Backend {
    async function renderDetailed(
        document: EncodedDocument,
        _signal?: AbortSignal,
        progress?: BackendProgress,
    ): Promise<BackendRenderResult> {
        log.documents.push(document)
        const result = (await render?.(document, progress)) ?? {
            pdf: pdfOf(irText(document)),
            pageCount: 1,
            warnings: [],
            diagnostics: [],
        }
        log.returned.push(result.pdf)
        return result
    }
    return {
        name: 'wasm',
        version: '9.8.7-fake',
        themeWarnings,
        threads: 1,
        render: async (document, signal, progress) =>
            (await renderDetailed(document, signal, progress)).pdf,
        renderDetailed,
        renderSync: unused,
        renderDetailedSync: unused,
        renderMarkup: unused,
        renderMarkupDetailed: unused,
        markupDebugPaths: unused,
        renderPreview: unused,
        renderMarkupPreview: unused,
        exportPages: async (source, pages) => {
            const pdf = pdfOf(`${source.join(' ')}, pages ${pages.join(' ')}`)
            log.returned.push(pdf)
            return pdf
        },
        mergePdfs: async (sources, parts) => {
            const files = sources.map((source) => source.join(' ')).join(' | ')
            const pdf = pdfOf(`${files}, parts ${parts.join(' ')}`)
            log.returned.push(pdf)
            return pdf
        },
        encryptPdf: async (source, { userPassword, permissions }) => {
            const text = new TextDecoder().decode(source)
            const pdf = pdfOf(`${text}, ${userPassword} ${permissions}`)
            log.returned.push(pdf)
            return pdf
        },
        encryptPdfSync: unused,
        // The source as the XML of `factur-x.xml`; none in an empty file.
        getInvoiceFile: async (source) => {
            if (source.length === 0) return undefined
            const xml = source.slice()
            log.returned.push(xml)
            return { name: 'factur-x.xml', xml }
        },
        stats: unused,
        registerFont: (font) => {
            if (new TextDecoder().decode(font) === 'not a font') {
                throw engineError(
                    'UNSUPPORTED_FONT',
                    'font 0 is not a valid TrueType, OpenType, WOFF or WOFF2 font',
                )
            }
            log.fonts.push(font)
        },
        close: unused,
    }
}

export function emptyLog(): BackendLog {
    return {
        inits: [],
        documents: [],
        returned: [],
        fonts: [],
    }
}

/** A worker served in this thread: `port` is the page's end. */
export interface ServedWorker {
    readonly port: MessagePort
    readonly log: BackendLog
    close(): void
}

export function servedWorker(
    options: FakeBackendOptions & {
        readonly open?: (init: WorkerEngineInit) => Promise<Backend>
    } = {},
): ServedWorker {
    const channel = new MessageChannel()
    const log = emptyLog()
    serveWorker(channel.port2, async (init) => {
        log.inits.push(init)
        return options.open?.(init) ?? fakeBackend(log, options)
    })
    return {
        port: channel.port1,
        log,
        close: () => {
            channel.port1.close()
            channel.port2.close()
        },
    }
}

type Listener = (event: RenderWorkerEvent) => void

/** A port that keeps what the page posts; tests answer by hand. */
export interface RecordingPort extends RenderWorkerPort {
    readonly posted: { readonly id: number; readonly type: string }[]
    /** Delivers a message to the page's listeners. */
    deliver(data: unknown): void
    /** Fires the worker's `error` event. */
    fail(message: string): void
    /** Delivers an event of `type` to the page's listeners. */
    dispatch(type: string, event: RenderWorkerEvent): void
}

export function recordingPort(): RecordingPort {
    const listeners = new Map<string, Set<Listener>>()
    function on(type: string): Set<Listener> {
        let set = listeners.get(type)
        if (set === undefined) {
            set = new Set()
            listeners.set(type, set)
        }
        return set
    }
    const posted: { readonly id: number; readonly type: string }[] = []
    return {
        posted,
        postMessage: (message) => {
            posted.push(
                message as { readonly id: number; readonly type: string },
            )
        },
        addEventListener: (type, listener) => {
            on(type).add(listener)
        },
        removeEventListener: (type, listener) => {
            on(type).delete(listener)
        },
        deliver: (data) => {
            for (const listener of on('message')) listener({ data })
        },
        fail: (message) => {
            for (const listener of on('error')) listener({ message })
        },
        dispatch: (type, event) => {
            for (const listener of on(type)) listener(event)
        },
    }
}
