import { defaultEngine, getInvoiceFile } from '../engine/render.ts'
import { openInvoiceWith } from './opened-invoice.ts'
import type { InvoicePlatform } from './Types/invoice-platform.types.ts'
import type {
    InvoiceProblem,
    InvoiceSource,
    OpenedInvoice,
    OpenInvoiceOptions,
} from './Types/open-invoice.types.ts'

const server: InvoicePlatform = {
    getInvoiceFile,
    withEngine: async (render, signal) => render(await defaultEngine(signal)),
}

/**
 * Opens an electronic invoice that you received: a Factur-X or ZUGFeRD PDF,
 * or the XML of an XRechnung or another invoice of EN 16931 in CII or UBL.
 *
 * ```ts
 * const received = await openInvoice(file) // the File of an upload
 * if (!received.invoice) return showMessage(received.message)
 *
 * received.invoice.number // 'RE-2026-0042'
 * received.invoice.totals.payableAmount // '838.95'
 * const { valid, errors } = await received.validate()
 * const pdf = await received.toPdf({ locale: 'de' })
 * ```
 *
 * A file without an invoice, a damaged one and a PDF with a password are no
 * errors: the result has no `invoice` then, but a `code` and a `message`.
 * The call only rejects if it is cancelled or the reader cannot be loaded.
 * `validate()`, `toReport()` and `toPdf()` always use the XML that was
 * opened, also if you change the bytes afterwards.
 */
export function openInvoice(
    source: InvoiceSource,
    options?: OpenInvoiceOptions,
): Promise<OpenedInvoice | InvoiceProblem> {
    return openInvoiceWith(server, source, options)
}
