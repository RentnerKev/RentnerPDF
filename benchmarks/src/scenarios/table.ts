import {
    formatLedgerCents,
    ledgerLayout,
    ledgerRows,
    ledgerSample,
} from '../lib/ledger.ts'
import type { TableScenario } from './Types/scenario.ts'

const rows = ledgerRows(10_000, 2026)
const headers = ledgerLayout.columns.map((column) => column.header)

// A header and 50 rows per page: 10,000 rows on 200 pages in every library.
export const tableScenario: TableScenario = {
    id: 's4',
    kind: 'table',
    title: 'Multi-page table (10,000 rows, repeated header, zebra rows)',
    pages: 200,
    rows,
    runningTotals: false,
    expectedText: [
        ...headers,
        rows[0]?.voucher ?? '',
        rows[0]?.amount ?? '',
        rows[5_000]?.text ?? '',
        rows.at(-1)?.voucher ?? '',
        rows.at(-1)?.amount ?? '',
    ],
    allText: [...headers, ...ledgerSample(rows, 97)],
    sampling: { minSamples: 5, batch: 5, coldRuns: 3 },
}

const statementRows = ledgerRows(24_000, 1226)
const total = statementRows.reduce((sum, row) => sum + row.amountCents, 0)
const firstPageBookings = ledgerLayout.rowsPerPage - 1
const firstPageTotal = statementRows
    .slice(0, firstPageBookings)
    .reduce((sum, row) => sum + row.amountCents, 0)

// S12-style statement: 24,000 rows with carried-forward and brought-forward
// rows ("Übertrag") at each of the 499 page breaks.
export const statementScenario: TableScenario = {
    id: 's12',
    kind: 'table',
    title: '500-page statement (24,000 rows, running totals)',
    pages: 500,
    rows: statementRows,
    runningTotals: true,
    expectedText: [
        ...headers,
        ledgerLayout.carryForwardLabel,
        // The carried-forward sum at the bottom of the first page.
        formatLedgerCents(firstPageTotal),
        statementRows[firstPageBookings - 1]?.voucher ?? '',
        statementRows[firstPageBookings]?.voucher ?? '',
        statementRows.at(-1)?.voucher ?? '',
    ],
    allText: [...headers, ...ledgerSample(statementRows, 211)],
    note: `RentnerPDF and Typst render the carried totals. The sum of all rows is ${formatLedgerCents(total)}.`,
    sampling: { minSamples: 3, batch: 3, coldRuns: 3 },
}
