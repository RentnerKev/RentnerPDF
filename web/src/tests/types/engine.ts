// Compile-time checks for the engine API of Phases 4 and 7a
// (tsconfig.type-tests.json).
import type {
    BatchRendered,
    BatchResult,
    DocumentInput,
    Engine,
    EngineOptions,
    EngineStats,
    FontSource,
    InvoiceFile,
    ir,
    Limits,
    MergeSource,
    PageSelection,
    PageSize,
    PdfBytes,
    PdfConfig,
    PdfEncryption,
    PdfPermissions,
    RentnerPdfError,
    RentnerPdfWarningCode,
    Style,
    WorkerEngine,
} from '../../index.ts'
import {
    configurePdf,
    createWorkerEngine,
    exportPages,
    getInvoiceFile,
    mergePdfs,
} from '../../index.ts'
// @ts-expect-error: replaced by `Engine.version`
import type { engineVersion } from '../../index.ts'
import type {
    PageNumbering as ReactPageNumbering,
    Style as ReactStyle,
} from '../../react.ts'

type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

declare const engine: Engine
declare const document: DocumentInput

export const options = {
    threads: 'auto',
    cache: { imageBytesMax: 0, shapedRunsMax: 1024 },
    limits: { maxPages: 500, maxImagePixels: Number.POSITIVE_INFINITY },
} satisfies EngineOptions

export const unlimited = { limits: 'unlimited' } satisfies EngineOptions

// @ts-expect-error: limits are known by name
export const typo: Limits = { maxPagez: 1 }

export const protectedFile = {
    userPassword: 'open',
    ownerPassword: 'change',
    permissions: { print: 'low-resolution', copy: false },
} satisfies PdfEncryption

// @ts-expect-error: permissions are known by name
export const wrongPermission: PdfPermissions = { copying: false }

// @ts-expect-error: a preview is not a file
void engine.renderPreview(document, { encryption: protectedFile })

// A stream is a response body, as PDF bytes are.
export function response(): Response {
    return new Response(
        engine.renderToStream(document, { signal: AbortSignal.timeout(1) }),
    )
}

export async function batches(): Promise<void> {
    for await (const item of engine.renderMany([document])) {
        const narrowed: true = true satisfies Equal<typeof item, BatchResult>
        if (item.ok) item.pdf satisfies Uint8Array
        else item.error satisfies unknown
        void narrowed
    }
    // With `stopOnError: true` the batch throws, so every item rendered.
    for await (const item of engine.renderMany([document], {
        stopOnError: true,
    })) {
        const narrowed: true = true satisfies Equal<typeof item, BatchRendered>
        item.pageCount satisfies number
        void narrowed
    }
}

export function stats(): number {
    const { shapedRunHits, rendersQueued } =
        engine.stats() satisfies EngineStats
    return shapedRunHits + rendersQueued
}

// Phase 7a lifecycle: fonts as bytes, data URLs, paths or URLs, registered later; engines
// dispose.
export const fonts = {
    fonts: [
        new Uint8Array(4),
        new ArrayBuffer(4),
        'data:font/ttf;base64,',
        'fonts/Brand.ttf',
        new URL('https://cdn.example.test/Brand.woff2'),
    ],
} satisfies EngineOptions

// @ts-expect-error: a font has a type, and a number is none
export const fontNumber: EngineOptions = { fonts: [4] }

export async function lifecycle(font: FontSource): Promise<void> {
    const registered: Promise<void> = engine.registerFont(font)
    await registered
    const closing: Promise<void> = engine.close()
    await closing
    engine satisfies Disposable & AsyncDisposable
    {
        await using scoped = engine
        void scoped
    }
    {
        using scoped = engine
        void scoped
    }
}

// The IR types that props use come from both JSX entries without `ir.`.
export const propTypes: true[] = [
    true satisfies Equal<Style, ir.Style>,
    true satisfies Equal<ReactStyle, ir.Style>,
    true satisfies Equal<PageSize, ir.PageSize>,
    true satisfies Equal<ReactPageNumbering, ir.PageNumbering>,
]

// Engines report their version; strict mode errors the warning they came from.
export const versions: string[] = [engine.version]
export function strictWarning(
    error: RentnerPdfError,
): RentnerPdfWarningCode | undefined {
    return error.warning
}
export type RemovedEngineVersion = typeof engineVersion

// Pages by index, with a rotation and as a range, on every engine.
export const selection = [
    2,
    { pageIndex: 0, rotate: 90 },
    { from: 3, to: 5 },
] as const satisfies readonly PageSelection[]
export const exported: Promise<PdfBytes>[] = [
    exportPages(new ArrayBuffer(4), { pages: selection }),
    engine.exportPages(new Uint8Array(4), { pages: selection }),
]
export const merging: Promise<PdfBytes>[] = [
    mergePdfs([new ArrayBuffer(4), { pdf: new Uint8Array(4) }]),
    engine.mergePdfs([{ pdf: new Uint8Array(4), pages: selection }], {
        signal: AbortSignal.timeout(1),
    }),
]
// The invoice XML of a PDF, as bytes for a server's reader.
export const invoices: Promise<InvoiceFile | undefined>[] = [
    getInvoiceFile(new ArrayBuffer(4)),
    engine.getInvoiceFile(new Uint8Array(4), {
        signal: AbortSignal.timeout(1),
    }),
]
export async function invoiceXml(): Promise<Uint8Array<ArrayBuffer>> {
    const file = await engine.getInvoiceFile(new Uint8Array(4))
    // @ts-expect-error: undefined without an invoice
    file.name satisfies string
    return file?.xml ?? new Uint8Array()
}
// @ts-expect-error: a selection needs its PDF
export const unknownSource: MergeSource = { pages: selection }
// @ts-expect-error: pages turn in quarter turns
export const crooked: PageSelection = { pageIndex: 0, rotate: 45 }
// @ts-expect-error: a range has both ends
export const openRange: PageSelection = { from: 3 }

// The worker comes with the package, or from the application.
export function workerEngines(worker: Worker, port: MessagePort) {
    // @ts-expect-error: the worker renders on WebAssembly with one thread
    void createWorkerEngine({ threads: 2 })
    // @ts-expect-error: a worker, not the URL of its script
    void createWorkerEngine({ worker: '/pdf.worker.js' })
    return [
        createWorkerEngine(),
        createWorkerEngine({ fonts: [new ArrayBuffer(4)], strict: true }),
        createWorkerEngine({ worker }),
        createWorkerEngine({ worker: port }),
        createWorkerEngine({ worker: undefined }),
    ] satisfies Promise<WorkerEngine>[]
}

// The worker engine shares the lifecycle; `terminate()` became `close()`.
export async function workerLifecycle(worker: WorkerEngine): Promise<void> {
    worker.version satisfies string
    await worker.registerFont(new ArrayBuffer(4))
    const pdf: PdfBytes = await worker.exportPages(new ArrayBuffer(4), {
        pages: selection,
    })
    void pdf
    const file: InvoiceFile | undefined = await worker.getInvoiceFile(pdf)
    void file
    await worker.close()
    worker satisfies Disposable & AsyncDisposable
    // @ts-expect-error: renamed to close()
    worker.terminate()
}

// One setup for all renders without `engine`: options, or a function.
export function configuration(
    font: Uint8Array,
    config: PdfConfig,
    load: () => Promise<EngineOptions>,
): void {
    configurePdf({ fonts: [font], defaultFont: false })
    configurePdf(() => ({ fonts: [font] }))
    configurePdf(load)
    configurePdf(config)
    // @ts-expect-error: the options, or a function that returns them
    configurePdf()
    // @ts-expect-error: the function, not its result
    configurePdf(load())
    // @ts-expect-error: no option of an engine
    configurePdf({ font })
}
