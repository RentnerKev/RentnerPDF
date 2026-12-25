// Placeholder data only: 60 positions, enough for two pages.
export interface InvoiceItem {
    readonly position: number
    readonly description: string
    readonly quantity: number
    readonly unitCents: number
    readonly amountCents: number
}

export interface Invoice {
    readonly number: string
    readonly recipient: string
    readonly items: readonly InvoiceItem[]
}

const services = [
    ['Server maintenance (monthly flat rate)', 48000],
    ['Workstation setup including data transfer', 9500],
    ['Firewall licence, 12 months', 34900],
    ['Remote support per started 15 minutes', 2250],
    ['Travel flat rate', 3500],
    ['Backup check and restore test', 12000],
] as const

function wait(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms))
}

/** Loads an invoice like a database query would. */
export async function loadInvoice(number: string): Promise<Invoice> {
    await wait(5)
    return {
        number,
        recipient: 'Example Ltd, 1 Sample Street, 12345 Sample Town',
        items: Array.from({ length: 60 }, (_, index): InvoiceItem => {
            const [description, unitCents] = services[index % services.length]!
            const quantity = (index % 3) + 1
            return {
                position: index + 1,
                description,
                quantity,
                unitCents,
                amountCents: quantity * unitCents,
            }
        }),
    }
}
