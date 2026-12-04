import { beforeAll, describe, expect, test } from 'bun:test'
import { extractText } from 'unpdf'
import type { Renderer } from '../../adapters/Types/adapter.ts'
import { typstAdapter } from '../../adapters/typst.ts'
import { loadAssets } from '../../lib/assets.ts'
import { formatLedgerCents, ledgerLayout } from '../../lib/ledger.ts'
import { reportPageLabel } from '../../lib/text-report.ts'
import { statementScenario } from '../../scenarios/table.ts'

describe('Typst statement pagination', () => {
    let renderer: Renderer
    beforeAll(async () => {
        renderer = await typstAdapter.setup(await loadAssets('s12'))
    })

    test.each([
        [0, []],
        [50, []],
        [51, [49]],
        [98, [49]],
        [100, [49, 97]],
    ] as const)(
        'keeps headers and carries in order for %i bookings',
        async (count, pageBreaks) => {
            const rows = statementScenario.rows.slice(0, count)
            const pages = pageBreaks.length + 1
            const pdf = await renderer.render({
                ...statementScenario,
                rows,
                pages,
            })
            const { text, totalPages } = await extractText(
                new Uint8Array(pdf),
                { mergePages: false },
            )
            const headers = ledgerLayout.columns
                .map((column) => column.header)
                .join(' ')
            const carry = (end: number): string => {
                const cents = rows
                    .slice(0, end)
                    .reduce((sum, row) => sum + row.amountCents, 0)
                return `Übertrag ${formatLedgerCents(cents)}`
            }

            expect(totalPages).toBe(pages)
            for (const [index, rawText] of text.entries()) {
                const start = pageBreaks[index - 1] ?? 0
                const end = pageBreaks[index] ?? count
                const page = rawText.replace(/\s+/gu, ' ').trim()
                expect(page.startsWith(headers)).toBe(true)
                expect(page.endsWith(reportPageLabel(index + 1, pages))).toBe(
                    true,
                )
                const bookingsAndCarries: string[] =
                    page.match(/BU-\d{6}|Übertrag(?: -?[\d.]+,\d{2} €)?/gu) ??
                    []
                expect(bookingsAndCarries).toEqual([
                    ...(index > 0 ? [carry(start)] : []),
                    ...rows.slice(start, end).map((row) => row.voucher),
                    ...(index < pages - 1 ? [carry(end)] : []),
                ])
            }
        },
    )
})
