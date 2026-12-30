import type { Engine } from '../../engine/Types/engine.types.ts'
import type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from '../../engine/Types/invoice-file.types.ts'

/**
 * What `openInvoice()` takes from the entry that it is imported from: servers
 * have an engine of their own, a page has one in a worker.
 */
export interface InvoicePlatform {
    /** Takes the XML out of a PDF. */
    readonly getInvoiceFile: (
        pdf: Uint8Array,
        options: GetInvoiceFileOptions,
    ) => Promise<InvoiceFile | undefined>
    /** Gives `render` the engine of the renders without `engine`. */
    readonly withEngine: <Result>(
        render: (engine: Pick<Engine, 'render'>) => Promise<Result>,
        signal: AbortSignal | undefined,
    ) => Promise<Result>
    /** Where the reader of the XML is, if `openInvoice()` is not told. */
    readonly assetBaseUrl?: () => string | URL | undefined
}
