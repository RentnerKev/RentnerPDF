import { describe, expect, test } from 'bun:test'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceValidationReport,
} from '../../../../invoice/Types/xml-invoice-validation.types.ts'
import { validateXmlInvoice } from '../../../../invoice/validate-xml-invoice.ts'
import {
    findingGroups,
    findingTargets,
    sectionOfTerm,
    validationDetails,
    reportNameOf,
    uncheckedPart,
    validationVerdict,
} from '../../../../react/Components/InvoiceView/invoice-validation.ts'
import { invoiceViewModel } from '../../../../react/Components/InvoiceView/invoice-view-model.ts'
import type { InvoiceSectionKey } from '../../../../react/Components/InvoiceView/Types/invoice-view.types.ts'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'
import {
    extendedXml,
    invalidXml,
    minimumXml,
    newerXml,
    validXml,
    warningXml,
} from './invoice-validations.ts'

const english = viewerText()

const headingIds = new Proxy({} as Record<InvoiceSectionKey, string>, {
    get: (_, section) => `heading-${String(section)}`,
})

async function viewOf(xml: string) {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return invoiceViewModel(reading.invoice, english)
}

async function reportOf(xml: string): Promise<XmlInvoiceValidationReport> {
    const result = await validateXmlInvoice(xml)
    if (result.status !== 'valid' && result.status !== 'invalid')
        throw new Error(JSON.stringify(result))
    return result
}

function finding(
    severity: XmlInvoiceFinding['severity'],
    rule: string,
    fields: readonly string[] = [],
): XmlInvoiceFinding {
    return {
        rule,
        severity,
        fields,
        message: `${rule} is broken.`,
        line: 3,
        column: 7,
        path: '/Invoice[1]',
    }
}

function reportWith(
    findings: readonly XmlInvoiceFinding[],
): XmlInvoiceValidationReport {
    return {
        status: findings.some(({ severity }) => severity === 'error')
            ? 'invalid'
            : 'valid',
        syntax: 'ubl-invoice',
        profile: undefined,
        specificationId: undefined,
        rules: 'EN 16931',
        findings,
        unchecked: [],
        truncated: false,
    }
}

test('finds the section of the view for each business term and group', () => {
    expect(
        [
            'BT-1',
            'BT-9',
            'BT-10',
            'BT-20',
            'BT-22',
            'BT-24',
            'BT-25',
            'BT-27',
            'BT-55',
            'BT-70',
            'BT-73',
            'BT-75',
            'BT-84',
            'BT-92',
            'BT-105',
            'BT-106',
            'BT-118',
            'BT-122',
            'BT-126',
            'BT-157-1',
            'BT-161',
            'BT-163',
            'BT-165',
        ].map(sectionOfTerm),
    ).toEqual([
        'document',
        'payment',
        'references',
        'payment',
        'notes',
        'document',
        'references',
        'parties',
        'parties',
        'delivery',
        'document',
        'delivery',
        'payment',
        'allowanceCharges',
        'allowanceCharges',
        'totals',
        'taxBreakdown',
        'references',
        'lines',
        'lines',
        'lines',
        'parties',
        'delivery',
    ])
    expect(
        [
            'BG-1',
            'BG-2',
            'BG-3',
            'BG-4',
            'BG-11',
            'BG-13',
            'BG-14',
            'BG-15',
            'BG-17',
            'BG-21',
            'BG-22',
            'BG-23',
            'BG-24',
            'BG-25',
            'BG-32',
        ].map(sectionOfTerm),
    ).toEqual([
        'notes',
        'document',
        'references',
        'parties',
        'parties',
        'delivery',
        'document',
        'delivery',
        'payment',
        'allowanceCharges',
        'totals',
        'taxBreakdown',
        'references',
        'lines',
        'lines',
    ])
    // Unknown numbers and other names point nowhere.
    for (const term of ['BT-166', 'BG-33', 'BT-X-12', 'BR-CO-10', '', 'BT-'])
        expect(sectionOfTerm(term)).toBeUndefined()
})

test('points a finding only to the sections that the view shows', async () => {
    const view = await viewOf(validXml())
    expect(view.delivery).toHaveLength(1)
    expect(view.notes).toEqual([])
    expect(
        findingTargets(
            english,
            ['BT-106', 'BT-131', 'BT-112', 'BT-22'],
            view,
            headingIds,
        ),
    ).toEqual([
        { title: 'Totals', headingId: 'heading-totals' },
        { title: 'Line items', headingId: 'heading-lines' },
    ])
    // Payment means alone show the payment section.
    const means = { ...view, payment: [] }
    expect(findingTargets(english, ['BG-16'], means, headingIds)).toEqual([
        { title: 'Payment', headingId: 'heading-payment' },
    ])
    expect(
        findingTargets(
            english,
            ['BG-16'],
            { ...means, paymentMeans: [] },
            headingIds,
        ),
    ).toEqual([])
})

/** The verdict on the validation of `xml`. */
async function verdictOf(xml: string) {
    return validationVerdict(english, {
        status: 'ready',
        result: await validateXmlInvoice(xml),
    })
}

test('states each verdict in a sentence', async () => {
    expect(validationVerdict(english, { status: 'validating' })).toEqual({
        verdict: 'validating',
        summary: 'Validating the invoice…',
    })
    expect(validationVerdict(english, { status: 'failed' })).toEqual({
        verdict: 'failed',
        summary: 'Could not validate the invoice.',
    })
    expect(await verdictOf(validXml())).toEqual({
        verdict: 'valid',
        summary: 'Valid: no errors or warnings.',
    })
    expect(await verdictOf(warningXml())).toEqual({
        verdict: 'warnings',
        summary: 'Valid with 1 warning.',
    })
    expect(await verdictOf(invalidXml())).toEqual({
        verdict: 'invalid',
        summary: 'Invalid: 3 errors, 1 warning.',
    })
    expect(await verdictOf(minimumXml())).toEqual({
        verdict: 'not-validatable',
        summary:
            'Not validatable. The profile MINIMUM does not conform to EN 16931, so its rules do not apply.',
    })
    expect(
        validationVerdict(english, {
            status: 'ready',
            result: { status: 'unsupported' },
        }),
    ).toEqual({
        verdict: 'failed',
        summary: 'The validation could not read the XML.',
    })
    const many = reportWith([
        ...Array.from({ length: 1000 }, () => finding('error', 'BR-01')),
        finding('warning', 'BR-51'),
        finding('warning', 'BR-51'),
    ])
    expect(
        validationVerdict(english, { status: 'ready', result: many }).summary,
    ).toBe('Invalid: 1,000 errors, 2 warnings.')
    expect(
        validationVerdict(english, {
            status: 'ready',
            result: reportWith([finding('error', 'BR-01')]),
        }).summary,
    ).toBe('Invalid: 1 error.')
})

test('names the profile, the syntax and the rules that were checked', async () => {
    expect(
        validationDetails(english, await validateXmlInvoice(validXml())),
    ).toEqual([
        { label: 'Profile', value: 'EN 16931' },
        { label: 'Syntax', value: 'Cross Industry Invoice (CII)' },
        { label: 'Rules', value: 'EN 16931' },
    ])
    expect(
        validationDetails(english, await validateXmlInvoice(invalidXml())),
    ).toEqual([
        { label: 'Profile', value: 'XRECHNUNG' },
        { label: 'Syntax', value: 'UBL credit note' },
        { label: 'Rules', value: 'EN 16931 and XRechnung 3.0.2' },
    ])
    // MINIMUM is checked against no rules at all.
    expect(
        validationDetails(english, await validateXmlInvoice(minimumXml())),
    ).toEqual([
        { label: 'Profile', value: 'MINIMUM' },
        { label: 'Syntax', value: 'Cross Industry Invoice (CII)' },
    ])
    expect(
        validationDetails(english, {
            ...reportWith([]),
            specificationId: 'urn:x',
        }),
    ).toContainEqual({ label: 'Profile', value: 'urn:x' })
    expect(validationDetails(english, reportWith([]))).toContainEqual({
        label: 'Profile',
        value: 'Unknown',
    })
    expect(validationDetails(english, { status: 'unsupported' })).toEqual([])
    const extended = await validateXmlInvoice(extendedXml())
    expect(extended).toMatchObject({ status: 'valid', profile: 'EXTENDED' })
})

test('lists the errors before the warnings and opens the first group', async () => {
    const view = await viewOf(invalidXml())
    const groups = findingGroups(
        english,
        await reportOf(invalidXml()),
        view,
        headingIds,
    )
    expect(
        groups.map(({ severity, title, isOpen, findings }) => [
            severity,
            title,
            isOpen,
            findings.map(({ key, finding: { rule } }) => [key, rule]),
        ]),
    ).toEqual([
        [
            'error',
            'Errors (3)',
            true,
            [
                [0, 'UBL-SR-46'],
                [1, 'UBL-SR-47'],
                [3, 'BR-CO-03'],
            ],
        ],
        ['warning', 'Warnings (1)', false, [[2, 'BR-51']]],
    ])
    const [errors, warnings] = groups
    expect(errors!.findings[2]).toMatchObject({
        position: expect.stringMatching(/^Line \d+, column \d+$/),
        targets: [{ title: 'Document', headingId: 'heading-document' }],
    })
    // The syntax rules name no business terms.
    expect(errors!.findings[0]!.targets).toEqual([])
    expect(warnings!.findings[0]!.targets).toEqual([
        { title: 'Payment', headingId: 'heading-payment' },
    ])
    // Without errors, the warnings are open.
    const valid = findingGroups(
        english,
        await reportOf(warningXml()),
        await viewOf(warningXml()),
        headingIds,
    )
    expect(valid.map(({ title, isOpen }) => [title, isOpen])).toEqual([
        ['Warnings (1)', true],
    ])
    expect(valid[0]!.findings[0]!.targets).toEqual([
        { title: 'Line items', headingId: 'heading-lines' },
    ])
    expect(
        findingGroups(english, await reportOf(validXml()), view, headingIds),
    ).toEqual([])
})

test('names a report after the PDF or the XML', () => {
    expect(reportNameOf('RE-2026-0042.pdf')).toBe(
        'RE-2026-0042-validation.json',
    )
    expect(reportNameOf('Rechnung 4711.PDF')).toBe(
        'Rechnung 4711-validation.json',
    )
    expect(reportNameOf('factur-x.xml')).toBe('factur-x-validation.json')
    expect(reportNameOf('ZUGFeRD/invoice.xml')).toBe(
        'ZUGFeRD_invoice-validation.json',
    )
    expect(reportNameOf('.xml')).toBe('document-validation.json')
})

describe('in German', () => {
    const german = viewerText(viewerGerman)

    test('states each verdict', async () => {
        async function summaryOf(xml: string) {
            return validationVerdict(german, {
                status: 'ready',
                result: await validateXmlInvoice(xml),
            }).summary
        }
        expect(
            await Promise.all(
                [validXml(), warningXml(), invalidXml(), minimumXml()].map(
                    summaryOf,
                ),
            ),
        ).toEqual([
            'Gültig: keine Fehler oder Warnungen.',
            'Gültig mit 1 Warnung.',
            'Ungültig: 3 Fehler, 1 Warnung.',
            'Nicht prüfbar. Das Profil MINIMUM entspricht nicht der EN 16931, daher gelten ihre Regeln nicht.',
        ])
        const { summary } = validationVerdict(german, {
            status: 'ready',
            result: reportWith([
                ...Array.from({ length: 1000 }, () =>
                    finding('error', 'BR-01'),
                ),
                finding('warning', 'BR-51'),
                finding('warning', 'BR-51'),
            ]),
        })
        expect(summary).toBe('Ungültig: 1.000 Fehler, 2 Warnungen.')
    })

    test('names what was checked, and keeps the findings', async () => {
        const report = await reportOf(invalidXml())
        expect(validationDetails(german, report)).toEqual([
            { label: 'Profil', value: 'XRECHNUNG' },
            { label: 'Syntax', value: 'UBL-Gutschrift' },
            { label: 'Regeln', value: 'EN 16931 und XRechnung 3.0.2' },
        ])
        const groups = findingGroups(
            german,
            report,
            await viewOf(invalidXml()),
            headingIds,
        )
        expect(groups.map(({ title }) => title)).toEqual([
            'Fehler (3)',
            'Warnungen (1)',
        ])
        const last = groups[0]!.findings[2]!
        expect(last.position).toMatch(/^Zeile \d+, Spalte \d+$/)
        expect(last.targets.map(({ title }) => title)).toEqual(['Dokument'])
        // The sentence of the engine, in English beside its rule.
        expect(last.finding).toBe(report.findings[3]!)
    })

    test('says what was not checked', async () => {
        const { unchecked } = await reportOf(newerXml())
        const texts = viewerGerman.uncheckedParts
        // The names of the elements are data of the invoice.
        expect(
            unchecked.map((part) => [part.code, uncheckedPart(german, part)]),
        ).toEqual([
            [
                'newer-elements',
                {
                    message:
                        'Diese Elemente neuerer CII-Versionen als D16B wurden nicht geprüft: ram:ModelID in SpecifiedTradeProduct.',
                    isEnglish: false,
                },
            ],
            ...(
                ['profile-schema', 'extended-rules', 'unused-elements'] as const
            ).map((code) => [code, { message: texts[code], isEnglish: false }]),
        ])
        // A language without a text of its own shows the English sentence.
        const [part] = unchecked
        expect(uncheckedPart(english, part!)).toEqual({
            message: part!.message,
            isEnglish: true,
        })
    })
})
