import type { TableColumn } from '../model/table.ts'

/** Synthetic placeholder data (no real personal data). */
export interface Party {
    readonly name: string
    readonly street: string
    readonly postalCode: string
    readonly city: string
    readonly country: string
}

export interface LineItem {
    readonly sku: string
    readonly name: string
    readonly quantity: number
    readonly unitCents: number
}

export interface InvoiceData {
    readonly number: string
    readonly date: string
    readonly dueDate: string
    readonly seller: Party
    readonly buyer: Party
    readonly items: readonly LineItem[]
    readonly logo: Uint8Array
    readonly notes: string
}

/** Row shape described by the invoice columns (element-based table). */
export interface InvoiceRow {
    readonly position: number
    readonly name: string
    readonly quantity: number
    readonly unitCents: number
    readonly totalCents: number
}

export interface LedgerRow {
    readonly date: string
    readonly reference: string
    readonly description: string
    readonly quantity: number
    readonly amountCents: number
}

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

export const invoiceColumns: readonly TableColumn<InvoiceRow>[] = [
    { key: 'position', header: '#', width: '10mm' },
    { key: 'name', header: 'Item', width: '1fr' },
    { key: 'quantity', header: 'Qty', width: '15mm', align: 'right' },
    {
        key: 'unitCents',
        header: 'Unit price',
        width: '30mm',
        align: 'right',
        format: euro,
    },
    {
        key: 'totalCents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        format: euro,
        sum: true,
    },
]

export const ledgerColumns: readonly TableColumn<LedgerRow>[] = [
    { key: 'date', header: 'Date', width: '22mm' },
    { key: 'reference', header: 'Reference', width: '28mm' },
    { key: 'description', header: 'Description', width: '1fr' },
    { key: 'quantity', header: 'Qty', width: '14mm', align: 'right' },
    {
        key: 'amountCents',
        header: 'Amount',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
]

/** Deterministic PRNG (mulberry32) so every run renders the same document. */
function random(seed: number): () => number {
    let state = seed >>> 0
    return () => {
        state = (state + 0x6d2b79f5) >>> 0
        let t = state
        t = Math.imul(t ^ (t >>> 15), t | 1)
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296
    }
}

const words = [
    'Consulting',
    'Licence',
    'Support',
    'Hardware',
    'Firewall',
    'Backup',
    'Server',
    'Client',
    'Network',
    'Telephony',
    'Training',
    'Maintenance',
]

function phrase(next: () => number, count: number): string {
    const parts: string[] = []
    for (let index = 0; index < count; index++) {
        parts.push(words[Math.floor(next() * words.length)] as string)
    }
    return parts.join(' ')
}

function day(next: () => number): string {
    const dayOfMonth = 1 + Math.floor(next() * 28)
    const month = 1 + Math.floor(next() * 12)
    return `${String(dayOfMonth).padStart(2, '0')}.${String(month).padStart(2, '0')}.2026`
}

/** A small fake PNG-like buffer; the spike never decodes it. */
export function logoBytes(size = 4096): Uint8Array {
    const bytes = new Uint8Array(size)
    bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
    for (let index = 8; index < size; index++) bytes[index] = index % 251
    return bytes
}

export function invoiceData(itemCount = 20, logo = logoBytes()): InvoiceData {
    const next = random(42)
    const items: LineItem[] = []
    for (let index = 0; index < itemCount; index++) {
        items.push({
            sku: `SKU-${1000 + index}`,
            name: `${phrase(next, 2)} & ${phrase(next, 1)} <${index + 1}>`,
            quantity: 1 + Math.floor(next() * 9),
            unitCents: 500 + Math.floor(next() * 99_500),
        })
    }
    return {
        number: '2026-0815',
        date: '30.11.2026',
        dueDate: '14.12.2026',
        seller: {
            name: 'Example Supplier GmbH',
            street: 'Musterstraße 1',
            postalCode: '12345',
            city: 'Musterstadt',
            country: 'Deutschland',
        },
        buyer: {
            name: 'Sample Customer AG',
            street: 'Beispielweg 2',
            postalCode: '54321',
            city: 'Beispielhausen',
            country: 'Deutschland',
        },
        items,
        logo,
        notes: 'Payment within 14 days without deduction. Thank you for your order – "quotes" & <brackets> stay intact.',
    }
}

export function ledgerRows(count = 10_000): LedgerRow[] {
    const next = random(7)
    return Array.from({ length: count }, (_, index) => ({
        date: day(next),
        reference: `RE-${String(index + 1).padStart(6, '0')}`,
        description: phrase(next, 3),
        quantity: 1 + Math.floor(next() * 20),
        amountCents: Math.floor(next() * 2_000_000) - 500_000,
    }))
}
