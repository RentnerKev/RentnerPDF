// Placeholder data only: 36 positions, enough for two pages.
export interface InvoiceItem {
    readonly position: string
    readonly description: string
    readonly quantity: string
    readonly unitCents: number
    readonly amountCents: number
}

export interface Invoice {
    readonly number: string
    readonly date: string
    readonly recipient: readonly string[]
    readonly items: readonly InvoiceItem[]
}

const services = [
    ['Wartung der Serverumgebung (Monatspauschale)', 48000],
    ['Einrichtung Arbeitsplatz-PC inkl. Datenübernahme', 9500],
    ['Firewall-Lizenz, Laufzeit 12 Monate', 34900],
    ['Fernwartung je angefangene 15 Minuten', 2250],
    ['Anfahrtspauschale', 3500],
    ['Backup-Kontrolle und Wiederherstellungstest', 12000],
] as const

export async function loadInvoice(number: string): Promise<Invoice> {
    const items = Array.from({ length: 36 }, (_, index): InvoiceItem => {
        const [description, unitCents] = services[index % services.length]!
        const quantity = (index % 3) + 1
        return {
            position: String(index + 1),
            description,
            quantity: String(quantity),
            unitCents,
            amountCents: quantity * unitCents,
        }
    })
    return {
        number,
        date: '01.12.2026',
        recipient: [
            'Musterkunde AG',
            'Abteilung Einkauf',
            'Beispielweg 23',
            '54321 Beispielstadt',
        ],
        items,
    }
}
