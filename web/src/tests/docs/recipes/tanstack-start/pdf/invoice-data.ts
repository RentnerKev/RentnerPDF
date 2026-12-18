// The app's own types and data access of the TanStack Start recipe, which
// it leaves out. Placeholder data only.

export interface InvoiceItem {
    readonly position: string
    readonly description: string
    readonly amountCents: number
}

export interface Invoice {
    readonly number: string
    readonly overdue: boolean
    readonly recipient: readonly string[]
    readonly items: readonly InvoiceItem[]
}

export const loadInvoice = async (number: string): Promise<Invoice> => ({
    number,
    overdue: false,
    recipient: ['Example Ltd', '1 Sample Street', 'Sample Town'],
    items: [
        {
            position: '1',
            description: 'Server maintenance',
            amountCents: 48_000,
        },
    ],
})
