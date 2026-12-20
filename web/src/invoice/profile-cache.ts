import type { GeneratedInvoiceXml } from './Types/generated-xml.ts'
import type { Invoice, InvoiceIssue, InvoiceProfile } from './Types/invoice.ts'
import type { XmlInvoiceFinding } from './Types/xml-invoice-validation.ts'

interface ProfileCache {
    issues?: readonly InvoiceIssue[]
    cii?: string
    /** The findings of the full validation of the XML in each syntax. */
    findings?: Partial<
        Record<GeneratedInvoiceXml['syntax'], readonly XmlInvoiceFinding[]>
    >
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
