// Compile-time checks for APIs promoted from experimental to stable
// (tsconfig.type-tests.json); promoted-invoices.ts has those for received
// invoices. The interfaces below are copies of what was
// promised in v1.4.0. New options, fields and stages may be added in 1.x; a
// change that no longer fits a copy breaks applications.
import type {
    BatchOptions,
    BatchProgress,
    DocumentInput,
    Engine,
    GetInvoiceFileOptions,
    InvoiceFile,
    RenderInput,
    RenderOptions,
    RenderProgress,
    RenderStage,
} from '../../index.ts'
import { getInvoiceFile } from '../../index.ts'
import type { RenderToPdfOptions } from '../../react.ts'
import { rentnerPdf, type RentnerPdfViteOptions } from '../../vite.ts'
import * as workerd from '../../workerd.ts'

/** What a callback for progress can read. */
interface PromisedProgress {
    readonly stage: string
    readonly page?: number
    readonly pages?: number
    readonly fraction: number
}

/** What a caller can pass to a render. */
interface PromisedRenderOptions {
    readonly signal?: AbortSignal
    readonly onProgress?: (progress: PromisedProgress) => void
}

interface PromisedInvoiceFile {
    readonly name: string
    readonly xml: Uint8Array<ArrayBuffer>
}

type PromisedInvoiceSearch = (
    source: Uint8Array | ArrayBuffer,
    options?: { readonly signal?: AbortSignal },
) => Promise<PromisedInvoiceFile | undefined>

/** What a Vite configuration passes to the plugin. */
interface PromisedViteOptions {
    readonly client?: 'error' | 'allow'
}

declare const engine: Engine
declare const document: DocumentInput

// `renderToStream()`: the bytes of a response body.
declare const renderToStream: Engine['renderToStream']
renderToStream satisfies (
    input: RenderInput,
    options?: PromisedRenderOptions,
) => ReadableStream<Uint8Array<ArrayBuffer>>
export const response = new Response(engine.renderToStream(document))

// `onProgress` of every render, and with the document's index of a batch.
declare const progress: RenderProgress
progress satisfies PromisedProgress
declare const batchProgress: BatchProgress
batchProgress satisfies PromisedProgress & { readonly index: number }
declare const promised: PromisedRenderOptions
promised satisfies RenderOptions
promised satisfies BatchOptions
promised satisfies RenderToPdfOptions
export const batch = {
    onProgress: ({ index, stage, fraction }) => {
        index satisfies number
        stage satisfies RenderStage
        fraction satisfies number
    },
} satisfies BatchOptions

// Stages may be added, but these stay.
export const stages = [
    'read',
    'layout',
    'write',
    'finish',
    'done',
] as const satisfies readonly RenderStage[]
// @ts-expect-error: stages are known by name
export const unknownStage: RenderStage = 'shape'
// @ts-expect-error: an update is read-only
progress.fraction = 1
// @ts-expect-error: only the stages after the layout know the page count
progress.pages satisfies number

// `getInvoiceFile()`, of the root, of an engine and in Cloudflare Workers.
getInvoiceFile satisfies PromisedInvoiceSearch
declare const getInvoiceFileOfEngine: Engine['getInvoiceFile']
getInvoiceFileOfEngine satisfies PromisedInvoiceSearch
workerd.getInvoiceFile satisfies PromisedInvoiceSearch
declare const invoice: InvoiceFile
invoice satisfies PromisedInvoiceFile
export const search = {
    signal: AbortSignal.timeout(1),
} satisfies GetInvoiceFileOptions

// `rentnerPdf()` of the Vite plugin: an object for `plugins`.
rentnerPdf satisfies (options?: PromisedViteOptions) => {
    readonly name: string
}
declare const viteOptions: PromisedViteOptions
viteOptions satisfies RentnerPdfViteOptions
// @ts-expect-error: a typing mistake would keep the default
rentnerPdf({ client: 'allowed' })
// @ts-expect-error: the hooks follow Vite and are internal
void rentnerPdf().transform
