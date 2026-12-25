import { describe, expect, test } from 'bun:test'
import type { SpawnSyncReturns } from 'node:child_process'
import {
    checkReportText,
    fontInfo,
    gateResult,
    missingStrings,
    missingStringsInOrder,
    qpdfResult,
    runGate,
} from '../../lib/gate.ts'
import { invoiceScenario } from '../../scenarios/invoice.ts'

function pdf(body: string): Uint8Array {
    return new TextEncoder().encode(body)
}

test('checks report paragraphs across page footers and still requires the page labels', () => {
    const extracted =
        'First half\nPage 1 of 2\nof a paragraph\nAfter the paragraph.\nPage 2 of 2'
    const findings = checkReportText(
        extracted,
        ['First half of a paragraph', 'Page 1 of 2', 'Page 3 of 3'],
        ['First half of a paragraph', 'After the paragraph.', 'Page 2 of 2'],
        true,
    )
    expect(findings).toEqual({ missing: ['Page 3 of 3'], lost: [] })
})

describe('missingStrings', () => {
    test('ignores whitespace differences from text extraction', () => {
        const text = 'Total 5.325,25 €\nPage 1 of\n1'
        expect(missingStrings(text, ['5.325,25 €', 'Page 1 of 1'])).toEqual([])
    })

    test('reports strings that are not present', () => {
        expect(missingStrings('Invoice', ['Invoice', 'Total'])).toEqual([
            'Total',
        ])
    })

    test('does not find a number inside a longer number', () => {
        // S11: chapter 1's title is missing, chapters 11 and 101 share its topic.
        const text =
            'Last paragraph.\n11 Finance report, part 11\nIntro.\n101 Finance report, part 101\n'
        const title = '1 Finance report, part 1'
        expect(missingStrings(text, [title])).toEqual([title])
        expect(missingStringsInOrder(text, [title])).toEqual([title])
        expect(
            checkReportText(text, [title, 'Page 1 of 5'], [], true).missing,
        ).toEqual([title, 'Page 1 of 5'])
        expect(missingStrings(`${title}\n${text}`, [title])).toEqual([])
        expect(missingStringsInOrder(`${text}${title}\n`, [title])).toEqual([])
    })

    test('finds numbers next to other numbers across whitespace', () => {
        const row = '01.01.2026BU-000001 Porto und Versand 4660 527,04 €'
        expect(missingStrings(row, ['527,04 €', '4660', 'BU-000001'])).toEqual(
            [],
        )
        expect(missingStrings('46601.527,04 €', ['1.527,04 €'])).toEqual([
            '1.527,04 €',
        ])
    })

    test('ignores discretionary hyphens and extraction controls in S6', () => {
        expect(
            missingStrings('Zahlungserinne\u00ad\nrung العرب\u0006ي\u0008ة', [
                'Zahlungserinnerung',
                'العربية',
                '中文',
            ]),
        ).toEqual(['中文'])
    })
})

describe('fontInfo', () => {
    test('counts embedded font programs', () => {
        const info = fontInfo(
            pdf('<< /FontFile2 5 0 R >> << /FontFile3 6 0 R >>'),
        )
        expect(info.embeddedFontFiles).toBe(2)
        expect(info.standard14).toEqual([])
    })

    test('detects standard 14 fonts, also subset-prefixed ones', () => {
        const info = fontInfo(
            pdf('/BaseFont /Helvetica /BaseFont /ABCDEF+Times-Roman'),
        )
        expect(info.standard14).toHaveLength(2)
    })
})

describe('gateResult', () => {
    test('informational and skipped checks do not fail the gate', () => {
        const result = gateResult([
            { name: 'pages', status: 'passed', required: true, detail: '' },
            { name: 'qpdf', status: 'skipped', required: true, detail: '' },
            {
                name: 'text-fidelity',
                status: 'failed',
                required: false,
                detail: '',
            },
        ])
        expect(result.passed).toBe(true)
    })

    test('a failed required check fails the gate', () => {
        const result = gateResult([
            { name: 'fonts', status: 'failed', required: true, detail: '' },
        ])
        expect(result.passed).toBe(false)
    })
})

function failed(name: string) {
    return expect.objectContaining({ name, status: 'failed', required: true })
}

function spawned(
    result: Partial<SpawnSyncReturns<string>>,
): SpawnSyncReturns<string> {
    return {
        pid: 1,
        output: [],
        stdout: '',
        stderr: '',
        status: 0,
        signal: null,
        ...result,
    }
}

function spawnError(code: string): Error {
    return Object.assign(new Error(`spawnSync qpdf ${code}`), { code })
}

describe('qpdfResult', () => {
    test('reports the errors from stderr on one line', () => {
        const check = qpdfResult(
            spawned({
                status: 2,
                stdout: 'checking out.pdf\nPDF Version: 1.7\nFile is not encrypted\n',
                stderr: 'ERROR: out.pdf (object 5 0): stream has wrong length\r\n',
            }),
        )
        expect(check).toEqual({
            name: 'qpdf',
            status: 'failed',
            required: true,
            detail: 'exit 2: ERROR: out.pdf (object 5 0): stream has wrong length · checking out.pdf · PDF Version: 1.7 · File is not encrypted',
        })
    })

    test('passes warnings and skips only a missing qpdf', () => {
        expect(qpdfResult(spawned({ status: 3 }))).toMatchObject({
            status: 'passed',
            detail: 'exit 3',
        })
        expect(
            qpdfResult(spawned({ status: null, error: spawnError('ENOENT') })),
        ).toMatchObject({ status: 'skipped', detail: 'qpdf not found on PATH' })
        expect(
            qpdfResult(spawned({ status: null, error: spawnError('EACCES') })),
        ).toMatchObject({
            status: 'failed',
            required: true,
            detail: 'qpdf did not run: spawnSync qpdf EACCES',
        })
    })
})

describe('runGate', () => {
    test('fails, instead of throwing, on a file pdf.js cannot read', async () => {
        const [empty, broken] = await Promise.all(
            [new Uint8Array(), pdf('%PDF-1.7\nno objects\n%%EOF\n')].map(
                async (bytes) => runGate(bytes, '', invoiceScenario),
            ),
        )
        expect(empty?.passed).toBe(false)
        expect(empty?.checks).toContainEqual(failed('header'))
        expect(empty?.checks).toContainEqual(failed('parse'))
        expect(broken?.passed).toBe(false)
        expect(broken?.checks).toContainEqual(
            expect.objectContaining({ name: 'header', status: 'passed' }),
        )
        expect(broken?.checks).toContainEqual(failed('parse'))
    })
})
