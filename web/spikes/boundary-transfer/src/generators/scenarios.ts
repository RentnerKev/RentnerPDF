import { document, page, table, text, view } from '../ir/factories.ts'
import type { TableColumn } from '../ir/Types/factories.types.ts'
import type { IrDocument, Role, Style } from '../ir/Types/ir.types.ts'
import {
    classNames,
    createRandom,
    isoDate,
    sentence,
    type Random,
} from './random.ts'
import type { Scenario, ScenarioId } from './Types/scenario.types.ts'

const styles: readonly Style[] = [
    { fs: 10, color: '#374151' },
    { p: 8, m: 4 },
    { w: 120.5, h: 24 },
    { fw: 600 },
    { fs: 14, fw: 700, color: '#111827', bg: '#f9fafb' },
]

interface TextSpec {
    className: string | undefined
    style: Style | undefined
    role: Role | undefined
    content: string
}

/** Generic report: pages × 9 sections × (1 view + 10 texts) = 100 nodes/page. */
function nodesScenario(id: ScenarioId, label: string, total: number): Scenario {
    return {
        id,
        label,
        prepare() {
            const random = createRandom(total)
            const pageCount = total / 100
            const sections = pageCount * 9
            const sectionClasses = Array.from({ length: sections }, () =>
                random.chance(0.8) ? random.pick(classNames) : undefined,
            )
            const specs: TextSpec[] = Array.from(
                { length: sections * 10 },
                (_, index) => ({
                    className: random.chance(0.7)
                        ? random.pick(classNames)
                        : undefined,
                    style: random.chance(0.15)
                        ? random.pick(styles)
                        : undefined,
                    role: index % 10 === 0 ? 'h2' : undefined,
                    content: sentence(random, 3, 14),
                }),
            )
            return () => {
                const pages = []
                let section = 0
                let spec = 0
                for (let pageIndex = 0; pageIndex < pageCount; pageIndex++) {
                    const children = []
                    for (let s = 0; s < 9; s++) {
                        const texts = []
                        for (let t = 0; t < 10; t++) {
                            const item = specs[spec++]!
                            texts.push(
                                text(
                                    {
                                        className: item.className,
                                        style: item.style,
                                        role: item.role,
                                    },
                                    item.content,
                                ),
                            )
                        }
                        children.push(
                            view(
                                { className: sectionClasses[section++] },
                                texts,
                            ),
                        )
                    }
                    pages.push(page({ className: 'p-12' }, children))
                }
                return [document(`Report ${id}`, pages)]
            }
        },
    }
}

interface InvoiceItem {
    pos: string
    description: string
    qty: number
    unitCents: number
    amountCents: number
}

interface InvoiceData {
    number: string
    date: string
    customer: readonly string[]
    items: InvoiceItem[]
    netCents: number
}

const invoiceColumns: readonly TableColumn<InvoiceItem>[] = [
    { key: 'pos', header: 'Pos.', width: 28 },
    { key: 'description', header: 'Beschreibung' },
    { key: 'qty', header: 'Menge', width: 40, align: 'end' },
    { key: 'unitCents', header: 'Einzelpreis', width: 70, align: 'end' },
    { key: 'amountCents', header: 'Betrag', width: 70, align: 'end' },
]

function invoiceData(random: Random, index: number): InvoiceData {
    const items: InvoiceItem[] = []
    let netCents = 0
    for (let pos = 1; pos <= 20; pos++) {
        const qty = random.int(1, 12)
        const unitCents = random.int(500, 250_000)
        netCents += qty * unitCents
        items.push({
            pos: String(pos),
            description: sentence(random, 2, 6),
            qty,
            unitCents,
            amountCents: qty * unitCents,
        })
    }
    return {
        number: `RE-2026-${String(index).padStart(5, '0')}`,
        date: isoDate(random),
        customer: [
            `Kunde ${index} GmbH`,
            `${sentence(random, 1, 2)}straße ${random.int(1, 200)}`,
            `${random.int(10_000, 99_999)} Großwallstadt`,
        ],
        items,
        netCents,
    }
}

const euro = (cents: number): string => `${(cents / 100).toFixed(2)} €`

/** S2-like one-page invoice: logo, address block, 20-row table, footer. */
function buildInvoice(data: InvoiceData): IrDocument {
    const tax = Math.round(data.netCents * 0.19)
    return document(`Rechnung ${data.number}`, [
        page({ className: 'p-12 text-sm text-gray-900' }, [
            view({ className: 'flex justify-between items-start' }, [
                view(
                    {
                        className: 'bg-gray-100',
                        style: { w: 120, h: 40 },
                        role: 'figure',
                    },
                    [],
                ),
                view({ className: 'text-right text-xs text-gray-500' }, [
                    text({ className: 'font-semibold' }, 'Muster IT GmbH'),
                    text({}, 'Beispielweg 1'),
                    text({}, '63868 Großwallstadt'),
                    text({}, 'Tel. 06022 000000'),
                ]),
            ]),
            view(
                { className: 'mt-8' },
                data.customer.map((line) => text({}, line)),
            ),
            text(
                { className: 'mt-8 text-xl font-bold', role: 'h1' },
                `Rechnung ${data.number}`,
            ),
            view({ className: 'flex gap-8 text-xs' }, [
                text({}, `Datum: ${data.date}`),
                text({}, `Leistungszeitraum: ${data.date}`),
            ]),
            table({
                className: 'mt-6 text-sm odd:bg-gray-50',
                data: data.items,
                columns: invoiceColumns,
            }),
            view({ className: 'mt-4 flex flex-col items-end tabular-nums' }, [
                text({}, `Netto ${euro(data.netCents)}`),
                text({}, `USt. 19 % ${euro(tax)}`),
                text(
                    { className: 'font-bold' },
                    `Gesamt ${euro(data.netCents + tax)}`,
                ),
            ]),
            view(
                {
                    className: 'mt-12 border-t pt-2 text-xs text-gray-500',
                    role: 'artifact',
                },
                [
                    text({}, 'Muster IT GmbH · Amtsgericht Musterstadt'),
                    text({}, 'IBAN DE00 0000 0000 0000 0000 00'),
                    text({}, 'Seite {page} von {pages}'),
                ],
            ),
        ]),
    ])
}

interface LedgerRow {
    date: string
    voucher: string
    description: string
    account: string
    debitCents: number
    creditCents: number
}

const accounts = Array.from(
    { length: 24 },
    (_, index) => `${4000 + index * 10} Erlöse`,
)

function ledgerRows(random: Random, count: number): LedgerRow[] {
    return Array.from({ length: count }, (_, index) => {
        const debit = random.chance(0.5)
        const amount = random.int(100, 2_500_000)
        return {
            date: isoDate(random),
            voucher: `BU-${String(index + 1).padStart(6, '0')}`,
            description: sentence(random, 3, 8),
            account: random.pick(accounts),
            debitCents: debit ? amount : 0,
            creditCents: debit ? 0 : amount,
        }
    })
}

const tableColumns: readonly TableColumn<LedgerRow>[] = [
    { key: 'date', header: 'Datum', width: 60 },
    { key: 'voucher', header: 'Beleg', width: 70 },
    { key: 'description', header: 'Buchungstext' },
    { key: 'account', header: 'Konto', width: 90 },
    { key: 'debitCents', header: 'Soll', width: 70, align: 'end' },
]

const ledgerColumns: readonly TableColumn<LedgerRow>[] = [
    ...tableColumns,
    { key: 'creditCents', header: 'Haben', width: 70, align: 'end' },
]

function ledgerDocument(
    title: string,
    rows: LedgerRow[],
    columns: readonly TableColumn<LedgerRow>[],
): IrDocument {
    return document(title, [
        page({ className: 'p-10 text-xs' }, [
            view({ className: 'flex justify-between mb-4' }, [
                text({ className: 'text-lg font-bold', role: 'h1' }, title),
                text(
                    { className: 'text-gray-500' },
                    'Zeitraum 01/2026–12/2026',
                ),
            ]),
            table({
                className: 'text-xs odd:bg-gray-50 tabular-nums',
                data: rows,
                columns,
            }),
            view(
                {
                    className: 'mt-4 text-gray-500 flex justify-between',
                    role: 'artifact',
                },
                [
                    text({}, 'Übertrag {carryForward}'),
                    text({}, 'Seite {page} von {pages}'),
                ],
            ),
        ]),
    ])
}

export const scenarios: readonly Scenario[] = [
    nodesScenario('nodes-1k', '1,000 nodes', 1_000),
    nodesScenario('nodes-100k', '100,000 nodes', 100_000),
    {
        id: 's2-invoice',
        label: 'S2 invoice (20 rows)',
        prepare() {
            const data = invoiceData(createRandom(2), 1)
            return () => [buildInvoice(data)]
        },
    },
    {
        id: 's4-table',
        label: 'S4 table (10,000 rows)',
        prepare() {
            const rows = ledgerRows(createRandom(4), 10_000)
            return () => [ledgerDocument('Umsatzliste', rows, tableColumns)]
        },
    },
    {
        id: 's12-ledger',
        label: 'S12 ledger (25,000 rows)',
        prepare() {
            const rows = ledgerRows(createRandom(12), 25_000)
            return () => [ledgerDocument('Kontoauszug', rows, ledgerColumns)]
        },
    },
    {
        id: 's8-batch',
        label: 'S8 batch (1,000 invoices)',
        prepare() {
            const random = createRandom(8)
            const invoices = Array.from({ length: 1_000 }, (_, index) =>
                invoiceData(random, index + 1),
            )
            return () => invoices.map(buildInvoice)
        },
    },
]

export function scenarioById(id: string): Scenario {
    const scenario = scenarios.find((candidate) => candidate.id === id)
    if (!scenario) throw new Error(`Unknown scenario ${id}`)
    return scenario
}
