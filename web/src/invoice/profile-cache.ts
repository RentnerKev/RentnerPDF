import type {
    GeneratedInvoiceXml,
    InvoiceXmlCheck,
} from './Types/generated-xml.types.ts'
import type {
    Invoice,
    InvoiceIssue,
    InvoiceProfile,
} from './Types/invoice.types.ts'
import type { XmlInvoiceFinding } from './Types/xml-invoice-validation.types.ts'

/** The findings once a validation has run; undefined if none could load. */
export type PendingFindings = Promise<readonly XmlInvoiceFinding[] | undefined>

/** A validation that runs now, for every output of an engine that needs it. */
interface PendingValidation {
    /** The engine's validation, undefined for outputs without one. */
    readonly validate: InvoiceXmlCheck['validate']
    readonly findings: PendingFindings
    /** Cancels it, and leaves it to later outputs to start another. */
    readonly cancel: () => void
    /** The outputs that wait for it. */
    waiting: number
}

interface ProfileCache {
    issues?: readonly InvoiceIssue[]
    cii?: string
    /** The findings of the full validation of the XML in each syntax. */
    findings?: Partial<
        Record<GeneratedInvoiceXml['syntax'], readonly XmlInvoiceFinding[]>
    >
    pending?: Partial<Record<GeneratedInvoiceXml['syntax'], PendingValidation>>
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
