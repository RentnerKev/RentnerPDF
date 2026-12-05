import type { Invoice, InvoiceIssue, InvoiceProfile } from './Types/invoice.ts'

interface ProfileCache {
    issues?: readonly InvoiceIssue[]
    cii?: string
}

type ProfileCaches = Partial<Record<InvoiceProfile, ProfileCache>>

const invoiceCaches = new WeakMap<Invoice, ProfileCaches | undefined>()

/** Only createInvoice can register its freshly constructed, deeply frozen data. */
export function registerInvoice(invoice: Invoice): void {
    invoiceCaches.set(invoice, undefined)
}

export function invoiceProfileCache(
    invoice: Invoice,
    profile: InvoiceProfile,
): ProfileCache | undefined {
    let profiles = invoiceCaches.get(invoice)
    if (profiles === undefined) {
        if (!invoiceCaches.has(invoice)) return undefined
        profiles = {}
        invoiceCaches.set(invoice, profiles)
    }
    return (profiles[profile] ??= {})
}
