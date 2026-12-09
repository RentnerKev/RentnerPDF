import { describe, expect, test } from 'bun:test'
import {
    checkReportText,
    fontInfo,
    gateResult,
    missingStrings,
    runGate,
} from '../../lib/gate.ts'
import { invoiceScenario } from '../../scenarios/invoice.ts'

const pdf = (body: string): Uint8Array => new TextEncoder().encode(body)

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

const failed = (name: string) =>
    expect.objectContaining({ name, status: 'failed', required: true })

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
