import { NodeCompiler } from '@myriaddreamin/typst-ts-node-compiler'
import { beforeAll, describe, expect, test } from 'bun:test'
import { extractText, getDocumentProxy } from 'unpdf'
import type { Renderer } from '../../adapters/Types/adapter.ts'
import { typstAdapter } from '../../adapters/typst.ts'
import { loadArabicFont, loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import { formatLedgerCents, ledgerLayout } from '../../lib/ledger.ts'
import { reportPageLabel } from '../../lib/text-report.ts'
import { readTypstArabic } from '../../lib/typst-arabic.ts'
import { harnessRoot } from '../../orchestrate/paths.ts'
import { statementScenario } from '../../scenarios/table.ts'
import { typographyScenario } from '../../scenarios/typography.ts'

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
