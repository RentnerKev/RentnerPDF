import { NodeCompiler } from '@myriaddreamin/typst-ts-node-compiler'
import { beforeAll, describe, expect, test } from 'bun:test'
import { extractText, getDocumentProxy, getResolvedPDFJS } from 'unpdf'
import type { Renderer } from '../../adapters/Types/adapter.types.ts'
import { typstAdapter } from '../../adapters/typst.ts'
import { loadArabicFont, loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import {
    formatLedgerCents,
    ledgerLayout,
    ledgerStatementPages,
} from '../../lib/ledger.ts'
import { reportPageLabel } from '../../lib/text-report.ts'
import { readTypstArabic } from '../../lib/typst-arabic.ts'
import { harnessRoot } from '../../orchestrate/paths.ts'
import { statementScenario, tableScenario } from '../../scenarios/table.ts'
import { typographyScenario } from '../../scenarios/typography.ts'

/**
 * The table rows below the header that carry the zebra fill, per page.
 * Typst paints each cell fill as a rectangle at the origin of a transform to
 * the cell's top-left corner.
 */
const zebraRows = async (bytes: Uint8Array): Promise<number[][]> => {
    const { OPS } = await getResolvedPDFJS()
    const pdf = await getDocumentProxy(new Uint8Array(bytes))
    return Promise.all(
        Array.from({ length: pdf.numPages }, async (_, index) => {
            const page = await pdf.getPage(index + 1)
            const { fnArray, argsArray } = await page.getOperatorList()
            let top = 0
            let header: number | undefined
            const rows = new Set<number>()
            fnArray.forEach((op: number, entry: number) => {
                const args: unknown = argsArray[entry]
                if (!Array.isArray(args)) return
                if (op === OPS.transform) top = Number(args[5])
                if (op !== OPS.setFillRGBColor) return
                if (args[0] === ledgerLayout.headerFill) header ??= top
                else if (
                    args[0] === ledgerLayout.zebraFill &&
                    header !== undefined
                )
                    rows.add(
                        Math.round((header - top) / ledgerLayout.rowHeight),
                    )
            })
            return [...rows].toSorted((a, b) => a - b)
        }),
    )
}

describe('Typst Arabic extraction', () => {
    let renderer: Renderer
    beforeAll(async () => {
        renderer = await typstAdapter.setup(await loadAssets('s6'))
    })

    test('preserves repeated letters and RTL word order', async () => {
        const arabic = 'ببيبة العربية'
        const bytes = await renderer.render({ ...typographyScenario, arabic })
        const pdf = await getDocumentProxy(new Uint8Array(bytes), {
            fontExtraProperties: true,
        })
        expect(await readTypstArabic(await pdf.getPage(1))).toBe(arabic)
    })

    test.each(['العربي', 'العريبة'])(
        'fails the required text check when the PDF shows %s',
        async (arabic) => {
            const bytes = await renderer.render({
                ...typographyScenario,
                arabic,
            })
            const gate = await runGate(bytes, '', typographyScenario, 'typst')
            expect(
                gate.checks.find((entry) => entry.name === 'text'),
            ).toMatchObject({
                required: true,
                status: 'failed',
                detail: `missing: ${typographyScenario.arabic}`,
            })
        },
    )

    test('keeps standard extraction when the glyph fallback cannot verify the outlines', async () => {
        const compiler = NodeCompiler.create({
            workspace: harnessRoot,
            fontArgs: [{ fontBlobs: [Buffer.from(await loadArabicFont())] }],
        })
        const { arabic } = typographyScenario
        const bytes = compiler.pdf(
            {
                mainFileContent:
                    '#set text(font: "Noto Naskh Arabic", fallback: false, lang: "ar", dir: rtl, features: ("ccmp": 0))\n#sys.inputs.word',
                inputs: { word: arabic },
            },
            { pdfTags: false },
        )
        const pdf = await getDocumentProxy(new Uint8Array(bytes), {
            fontExtraProperties: true,
        })
        expect((await extractText(pdf, { mergePages: true })).text).toBe(arabic)
        expect(await readTypstArabic(await pdf.getPage(1))).toBeUndefined()
        const probe = {
            ...typographyScenario,
            expectedText: [arabic],
            allText: [arabic],
        }
        const gate = await runGate(bytes, '', probe, 'typst')
        expect(gate.checks.find((entry) => entry.name === 'text')?.status).toBe(
            'passed',
        )
    })
})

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

// RentnerPDF (`odd:`), React-PDF and pdfmake stripe the 1st, 3rd, ... booking
// of the whole ledger; Typst must not be one row out of phase.
describe('Typst ledger zebra rows', () => {
    let renderer: Renderer
    beforeAll(async () => {
        renderer = await typstAdapter.setup(await loadAssets('s4'))
    })

    test('stripes the first booking of the S4 table', async () => {
        const rows = tableScenario.rows.slice(0, 5)
        const pdf = await renderer.render({ ...tableScenario, rows, pages: 1 })
        expect(await zebraRows(new Uint8Array(pdf))).toEqual([[1, 3, 5]])
    })

    test('stripes S12 bookings by their ledger index on every page', async () => {
        const rows = statementScenario.rows.slice(0, 100)
        const pages = ledgerStatementPages(rows)
        const pdf = await renderer.render({
            ...statementScenario,
            rows,
            pages: pages.length,
        })
        let offset = 0
        const striped = (await zebraRows(new Uint8Array(pdf))).flatMap(
            (tableRows, index) => {
                const page = pages[index]
                const first = offset
                offset += page?.rows.length ?? 0
                const brought = page?.broughtForward === null ? 0 : 1
                return tableRows.map((row) => first + row - 1 - brought)
            },
        )
        expect(pages.length).toBe(3)
        expect(striped).toEqual(
            rows.flatMap((_, index) => (index % 2 === 0 ? [index] : [])),
        )
    })
})
