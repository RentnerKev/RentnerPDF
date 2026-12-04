import { describe, expect, test } from 'bun:test'
import {
    formatLedgerCents,
    ledgerLayout,
    ledgerRows,
    ledgerSample,
} from '../../lib/ledger.ts'

describe('ledger rows', () => {
    test('format cents like RentnerPDF number formats', () => {
        expect(formatLedgerCents(0)).toBe('0,00 €')
        expect(formatLedgerCents(5)).toBe('0,05 €')
        expect(formatLedgerCents(-99)).toBe('-0,99 €')
        expect(formatLedgerCents(123_456)).toBe('1.234,56 €')
        expect(formatLedgerCents(-123_456_789)).toBe('-1.234.567,89 €')
    })

    test('are the same for a seed', () => {
        expect(ledgerRows(50, 7)).toEqual(ledgerRows(50, 7))
        expect(ledgerRows(50, 7)).not.toEqual(ledgerRows(50, 8))
        const [first] = ledgerRows(1, 7)
        expect(first?.voucher).toBe('BU-000001')
        expect(first?.amount).toBe(formatLedgerCents(first?.amountCents ?? 0))
    })

    test('a page holds the header and exactly 50 rows', () => {
        const { margins, rowHeight, rowsPerPage } = ledgerLayout
        const available = 841.89 - margins.top - margins.bottom
        const slotsWithHeader = rowsPerPage + 1
        expect(Math.floor(available / rowHeight)).toBe(slotsWithHeader)
        expect(available - slotsWithHeader * rowHeight).toBeGreaterThan(5)
    })

    test('samples every step-th row and the last one', () => {
        const rows = ledgerRows(10, 1)
        expect(ledgerSample(rows, 5)).toHaveLength(3 * 5)
    })
})
