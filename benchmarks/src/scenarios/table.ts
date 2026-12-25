import {
    formatLedgerCents,
    ledgerLayout,
    ledgerRows,
    ledgerSample,
} from '../lib/ledger.ts'
import type { TableScenario } from './Types/scenario.types.ts'

const headers = ledgerLayout.columns.map((column) => column.header)

type LedgerData = Pick<TableScenario, 'rows' | 'expectedText' | 'allText'>
type StatementData = LedgerData & { readonly note: string }

let cachedTable: LedgerData | undefined
let cachedStatement: StatementData | undefined

// Each ledger is prepared only in processes that use it, before rendering.
const tableData = (): LedgerData => {
    if (cachedTable !== undefined) return cachedTable
    const rows = ledgerRows(10_000, 2026)
    cachedTable = {
        rows,
        expectedText: [
            ...headers,
            rows[0]?.voucher ?? '',
            rows[0]?.amount ?? '',
            rows[5_000]?.text ?? '',
            rows.at(-1)?.voucher ?? '',
            rows.at(-1)?.amount ?? '',
        ],
        allText: [...headers, ...ledgerSample(rows, 97)],
    }
    return cachedTable
}

// A header and 50 rows per page: 10,000 rows on 200 pages in every library.
export const tableScenario: TableScenario = {
    id: 's4',
    kind: 'table',
    title: 'Multi-page table (10,000 rows, repeated header, zebra rows)',
    pages: 200,
    get rows() {
        return tableData().rows
    },
    runningTotals: false,
    get expectedText() {
        return tableData().expectedText
    },
    get allText() {
        return tableData().allText
    },
    sampling: { minSamples: 5, batch: 5, coldRuns: 3 },
    prepare: async () => {
        tableData()
    },
}

const statementData = (): StatementData => {
    if (cachedStatement !== undefined) return cachedStatement
    const rows = ledgerRows(24_000, 1226)
    const total = rows.reduce((sum, row) => sum + row.amountCents, 0)
    const firstPageBookings = ledgerLayout.rowsPerPage - 1
    const firstPageTotal = rows
        .slice(0, firstPageBookings)
        .reduce((sum, row) => sum + row.amountCents, 0)
    cachedStatement = {
        rows,
        expectedText: [
            ...headers,
            ledgerLayout.carryForwardLabel,
            // The carried-forward sum at the bottom of the first page.
            formatLedgerCents(firstPageTotal),
            rows[firstPageBookings - 1]?.voucher ?? '',
            rows[firstPageBookings]?.voucher ?? '',
            rows.at(-1)?.voucher ?? '',
        ],
        allText: [...headers, ...ledgerSample(rows, 211)],
        note: `RentnerPDF and Typst render the carried totals. The sum of all rows is ${formatLedgerCents(total)}.`,
    }
    return cachedStatement
}

// S12-style statement: 24,000 rows with carried-forward and brought-forward
// rows ("Übertrag") at each of the 499 page breaks.
export const statementScenario: TableScenario = {
    id: 's12',
    kind: 'table',
    title: '500-page statement (24,000 rows, running totals)',
    pages: 500,
    get rows() {
        return statementData().rows
    },
    runningTotals: true,
    get expectedText() {
        return statementData().expectedText
    },
    get allText() {
        return statementData().allText
    },
    get note() {
        return statementData().note
    },
    sampling: { minSamples: 3, batch: 3, coldRuns: 3 },
    prepare: async () => {
        statementData()
    },
}
