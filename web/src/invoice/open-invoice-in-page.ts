import { pageAssetBaseUrl } from '../engine/pdf-config.ts'
import { openInvoiceWith } from './opened-invoice.ts'
import type { InvoicePlatform } from './Types/invoice-platform.types.ts'
import type {
    InvoiceProblem,
    InvoiceSource,
    OpenedInvoice,
    OpenInvoiceOptions,
} from './Types/open-invoice.types.ts'

/** The engine of `usePdf()`, loaded and started when an invoice needs it. */
async function sharedEngine() {
    return (await import('../worker/shared-engine.ts')).withSharedEngine
}

const page: InvoicePlatform = {
    getInvoiceFile: async (pdf, options) =>
        (await sharedEngine())(
            (engine) => engine.getInvoiceFile(pdf, options),
            options.signal,
        ),
    withEngine: async (render, signal) =>
        (await sharedEngine())(render, signal),
    assetBaseUrl: pageAssetBaseUrl,
}

/**
 * The root `openInvoice()` in a browser. The PDF engine runs in the worker
 * that the page has for `usePdf()`, and XML does without it.
 */
export function openInvoice(
    source: InvoiceSource,
    options?: OpenInvoiceOptions,
): Promise<OpenedInvoice | InvoiceProblem> {
    return openInvoiceWith(page, source, options)
}
