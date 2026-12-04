// Ledger rows for the table scenarios (S4, S12): deterministic placeholder
// bookings and the page geometry every adapter uses. Rows are 14 pt high in
// every library (an explicit row height), and a page holds the header and
// exactly 50 rows with room to spare, so all libraries end at the same page
// count even where their text metrics differ slightly.
import type { LedgerRow } from '../scenarios/Types/scenario.ts'

/** mulberry32: a small, fast, seeded pseudo-random number generator. */
const random = (seed: number): (() => number) => {
    let state = seed >>> 0
    return () => {
        state = (state + 0x6d2b79f5) >>> 0
        let value = state
        value = Math.imul(value ^ (value >>> 15), value | 1)
        value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
        return ((value ^ (value >>> 14)) >>> 0) / 4_294_967_296
    }
}

const texts = [
    'Miete Büroräume',
    'Stromabschlag',
    'Wartungsvertrag Server',
    'Softwarelizenzen',
    'Telefon und Internet',
    'Reisekosten Kundentermin',
    'Gutschrift Kunde',
    'Porto und Versand',
    'Fortbildung Mitarbeiter',
    'Hosting Rechenzentrum',
    'Bürobedarf',
    'Kfz-Versicherung',
    'Bewirtung Geschäftspartner',
    'Zahlungseingang Rechnung',
]

const accounts = [
    '4210',
    '4240',
    '4806',
    '4964',
    '4920',
    '4660',
    '8400',
    '4910',
]

const two = (value: number): string => String(value).padStart(2, '0')

/**
 * Writes cents like RentnerPDF's number format `{ minorUnits: 2,
 * decimal: ',', group: '.', suffix: ' €' }`, so every library prints the
 * same strings: `-1.234,56 €`.
 */
export const formatLedgerCents = (cents: number): string => {
    const digits = String(Math.abs(cents)).padStart(3, '0')
    const integer = digits.slice(0, -2)
    const grouped = integer.replace(/\B(?=(\d{3})+(?!\d))/g, '.')
    return `${cents < 0 ? '-' : ''}${grouped},${digits.slice(-2)} €`
}

/** `count` bookings, the same for a given seed. */
export const ledgerRows = (count: number, seed: number): LedgerRow[] => {
    const next = random(seed)
    return Array.from({ length: count }, (_, index) => {
        const cents = Math.round((next() - 0.35) * 500_000)
        return {
            date: `${two((index % 28) + 1)}.${two((Math.floor(index / 28) % 12) + 1)}.2026`,
            voucher: `BU-${String(index + 1).padStart(6, '0')}`,
            text: texts[Math.floor(next() * texts.length)] ?? '',
            account: accounts[Math.floor(next() * accounts.length)] ?? '',
            amountCents: cents,
            amount: formatLedgerCents(cents),
        }
    })
}

/** Page geometry and styling shared by every table adapter, in points. */
export const ledgerLayout = {
    margins: { top: 42, right: 57, bottom: 78, left: 57 },
    fontSize: 8,
    rowHeight: 14,
    /** Row slots below the repeated header, including any carry rows. */
    rowsPerPage: 50,
    cellPaddingX: 3,
    headerFill: '#e5e7eb',
    zebraFill: '#f3f4f6',
    /** Fixed widths; `null` takes the remaining width. */
    columns: [
        { header: 'Datum', width: 60, align: 'left' },
        { header: 'Beleg', width: 60, align: 'left' },
        { header: 'Buchungstext', width: null, align: 'left' },
        { header: 'Konto', width: 50, align: 'left' },
        { header: 'Betrag', width: 70, align: 'right' },
    ],
    carryForwardLabel: 'Übertrag',
    broughtForwardLabel: 'Übertrag',
} as const

/** The cells of a row in column order, as printed. */
export const ledgerCells = (row: LedgerRow): readonly string[] => [
    row.date,
    row.voucher,
    row.text,
    row.account,
    row.amount,
]

interface LedgerStatementPage {
    readonly rows: readonly (readonly string[])[]
    readonly broughtForward: string | null
    readonly carryForward: string | null
}

/** Use one row for each transfer that crosses a page boundary. */
export const ledgerStatementPages = (
    rows: readonly LedgerRow[],
): LedgerStatementPage[] => {
    const pages: LedgerStatementPage[] = []
    let start = 0
    let runningCents = 0
    do {
        const broughtForward = pages.at(-1)?.carryForward ?? null
        const availableRows =
            ledgerLayout.rowsPerPage - (broughtForward === null ? 0 : 1)
        const lastPage = rows.length - start <= availableRows
        const pageRows = rows.slice(
            start,
            start + availableRows - (lastPage ? 0 : 1),
        )
        for (const row of pageRows) runningCents += row.amountCents
        pages.push({
            rows: pageRows.map(ledgerCells),
            broughtForward,
            carryForward: lastPage ? null : formatLedgerCents(runningCents),
        })
        start += pageRows.length
    } while (start < rows.length)
    return pages
}

/** Strings of every `step`-th row and the last one, for text fidelity. */
export const ledgerSample = (
    rows: readonly LedgerRow[],
    step: number,
): string[] =>
    rows
        .filter((_, index) => index % step === 0 || index === rows.length - 1)
        .flatMap((row) => ledgerCells(row))
