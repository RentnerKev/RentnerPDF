import { describe, expect, test } from 'bun:test'
import { fontInfo, gateResult, missingStrings } from '../../lib/gate.ts'

const pdf = (body: string): Uint8Array => new TextEncoder().encode(body)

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
