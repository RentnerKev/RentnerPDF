// How the KoSIT comparison of the invoice corpus reads reports, compares
// verdicts and binds a recording to the cases that KoSIT checked.
import { describe, expect, test } from 'bun:test'
import {
    caseSnapshots,
    changedCases,
    type InvoiceCase,
} from '../../../../scripts/standards/invoice-corpus.ts'
import {
    expectedScenario,
    kositAssessment,
    verdictDifferences,
} from '../../../../scripts/standards/invoice-validation.ts'
import { en16931Scenarios } from '../../../../scripts/standards/validators.ts'

const xrechnungUbl: Pick<InvoiceCase, 'name' | 'base'> = {
    name: 'case',
    base: 'invoice.xrechnung.ubl.xml',
}

/**
 * A report in KoSIT's layout, reduced to what the comparison reads; null
 * leaves the scenario or the verdict out.
 */
function report({
    scenario = 'EN16931 XRechnung (UBL Invoice)',
    verdict = 'reject',
    messages = ['<rep:message level="error" code="BR-01">Text</rep:message>'],
}: {
    scenario?: string | null
    verdict?: string | null
    messages?: string[]
} = {}): string {
    const matched =
        scenario === null
            ? '<rep:noScenarioMatched/>'
            : `<rep:scenarioMatched><s:scenario><s:name>${scenario}</s:name></s:scenario><rep:validationStepResult>${messages.join('')}</rep:validationStepResult></rep:scenarioMatched>`
    const assessment =
        verdict === null
            ? ''
            : `<rep:assessment><rep:${verdict}><rep:explanation/></rep:${verdict}></rep:assessment>`
    return `<rep:report xmlns:rep="urn:rep" xmlns:s="urn:s">${matched}${assessment}</rep:report>`
}

describe('kositAssessment', () => {
    test('reads the verdict and the findings', () => {
        expect(kositAssessment(report(), xrechnungUbl)).toEqual({
            accepted: false,
            findings: { errors: ['BR-01'], warnings: [] },
        })
        expect(
            kositAssessment(
                report({ verdict: 'accept', messages: [] }),
                xrechnungUbl,
            ),
        ).toEqual({ accepted: true, findings: { errors: [], warnings: [] } })
    })

    test('rejects a report without the scenario of the case', () => {
        expect(() =>
            kositAssessment(report({ scenario: null }), xrechnungUbl),
        ).toThrow('KoSIT matched no scenario for case')
        expect(() =>
            kositAssessment(
                report({ scenario: 'EN16931 (UBL Invoice)' }),
                xrechnungUbl,
            ),
        ).toThrow('KoSIT chose the scenario EN16931 (UBL Invoice) for case')
    })

    test('rejects a report without a verdict or with one its errors contradict', () => {
        expect(() =>
            kositAssessment(report({ verdict: null }), xrechnungUbl),
        ).toThrow('KoSIT assessed nothing for case')
        expect(() =>
            kositAssessment(report({ verdict: 'accept' }), xrechnungUbl),
        ).toThrow("KoSIT's verdict on case (accept) does not follow")
        expect(() =>
            kositAssessment(report({ messages: [] }), xrechnungUbl),
        ).toThrow("KoSIT's verdict on case (reject) does not follow")
    })
})

test('expectedScenario follows the profile and syntax of the base', () => {
    expect(expectedScenario('a.en16931.cii.xml').test('EN16931 (CII)')).toBe(
        true,
    )
    expect(
        expectedScenario('a.en16931.cii.xml').test('EN16931 XRechnung (CII)'),
    ).toBe(false)
    const ubl = expectedScenario('credit-note.xrechnung.ubl.xml')
    expect(ubl.test('EN16931 XRechnung (UBL CreditNote)')).toBe(true)
    expect(ubl.test('EN16931 XRechnung Extension (UBL Invoice)')).toBe(false)
    expect(() => expectedScenario('a.xml')).toThrow('no profile and syntax')
})

/** The match of a KoSIT scenario by the specification identifier. */
const match = (path: string, id: string) =>
    `<match>exists(/${path}/text() = '${id}')</match>`

describe('en16931Scenarios', () => {
    const plain = 'urn:cen.eu:en16931:2017'
    const scenarios = [
        match('Invoice/cbc:CustomizationID', plain),
        match('CreditNote/cbc:CustomizationID', plain),
        match('ram:ID', plain),
    ]

    test('takes every specification based on EN 16931 but XRechnung', () => {
        const xrechnung = match('ram:ID', `${plain}#compliant#xrechnung_3.0`)
        const adapted = en16931Scenarios([...scenarios, xrechnung].join('\n'))
        expect(adapted).not.toContain(`/text() = '${plain}'`)
        expect(
            adapted.split(
                `[starts-with(., '${plain}') and not(contains(lower-case(.), 'xrechnung'))]`,
            ),
        ).toHaveLength(4)
        expect(adapted).toContain(xrechnung)
    })

    test('refuses a configuration with other scenarios', () => {
        expect(() => en16931Scenarios(scenarios[0]!)).toThrow(
            'has 1 scenarios of EN 16931, expected 3',
        )
    })
})

describe('verdictDifferences', () => {
    const invalid: InvoiceCase = {
        name: 'case',
        base: 'invoice.xrechnung.ubl.xml',
        edits: [],
        expected: { errors: ['BR-01'], warnings: [] },
    }
    const rejected = {
        accepted: false,
        findings: { errors: ['BR-01'], warnings: [] },
    }

    test('passes when the verdicts agree', () => {
        expect(
            verdictDifferences(invalid, rejected, {
                valid: false,
                findings: rejected.findings,
            }),
        ).toEqual([])
    })

    test('reports a verdict that differs from KoSIT', () => {
        expect(
            verdictDifferences(invalid, rejected, {
                valid: true,
                findings: rejected.findings,
            }),
        ).toEqual(['RentnerPDF finds the invoice valid, KoSIT invalid'])
        expect(
            verdictDifferences(
                { ...invalid, expected: { errors: [], warnings: [] } },
                rejected,
                { valid: false, findings: rejected.findings },
            ),
        ).toEqual([
            'KoSIT finds the invoice invalid, the recorded findings valid',
        ])
    })

    test('compares a deliberate deviation with its own findings', () => {
        const deviation = {
            ...invalid,
            deviation: {
                reason: 'On purpose',
                findings: { errors: [], warnings: ['BR-01'] },
            },
        }
        const valid = {
            valid: true,
            findings: { errors: [], warnings: ['BR-01'] },
        }
        expect(verdictDifferences(deviation, rejected, valid)).toEqual([])
        expect(
            verdictDifferences(deviation, rejected, { ...valid, valid: false }),
        ).toEqual([
            'RentnerPDF finds the invoice invalid, its deliberate deviation valid',
        ])
    })
})

test('changedCases finds what changed after the snapshot', () => {
    const snapshots = caseSnapshots().slice(0, 3)
    const cases = snapshots.map(({ invoiceCase }) => invoiceCase)
    expect(changedCases(snapshots, cases)).toEqual([])
    const [first, second, third] = cases as [
        InvoiceCase,
        InvoiceCase,
        InvoiceCase,
    ]
    const added: InvoiceCase = { ...first, name: 'added' }
    expect(
        changedCases(snapshots, [
            { ...first, base: second.base },
            { ...second, edits: [['<', '<']] },
            added,
        ]),
    ).toEqual([first.name, second.name, 'added', third.name])
    expect(
        changedCases(
            [{ ...snapshots[0]!, xml: `${snapshots[0]!.xml} ` }],
            [first],
        ),
    ).toEqual([first.name])
})
