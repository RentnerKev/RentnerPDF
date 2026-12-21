import { expect, test } from 'bun:test'
import { readXmlInvoice } from '../../../../invoice/read-xml-invoice.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceValidationReport,
} from '../../../../invoice/Types/xml-invoice-validation.ts'
import { validateXmlInvoice } from '../../../../invoice/validate-xml-invoice.ts'
import {
    findingGroups,
    findingTargets,
    sectionOfTerm,
    validationDetails,
    reportNameOf,
    validationVerdict,
} from '../../../../react/Components/InvoiceView/invoice-validation.ts'
import { invoiceViewModel } from '../../../../react/Components/InvoiceView/invoice-view-model.ts'
import type { InvoiceSectionKey } from '../../../../react/Components/InvoiceView/Types/invoice-view.ts'
import {
    extendedXml,
    invalidXml,
    minimumXml,
    validXml,
    warningXml,
} from './invoice-validations.ts'

const headingIds = new Proxy({} as Record<InvoiceSectionKey, string>, {
    get: (_, section) => `heading-${String(section)}`,
})

async function viewOf(xml: string) {
    const reading = await readXmlInvoice(xml)
    if (reading.status !== 'ready') throw new Error(JSON.stringify(reading))
    return invoiceViewModel(reading.invoice)
}

async function reportOf(xml: string): Promise<XmlInvoiceValidationReport> {
    const result = await validateXmlInvoice(xml)
    if (result.status !== 'valid' && result.status !== 'invalid')
        throw new Error(JSON.stringify(result))
    return result
}

const finding = (
    severity: XmlInvoiceFinding['severity'],
    rule: string,
    fields: readonly string[] = [],
): XmlInvoiceFinding => ({
    rule,
    severity,
    fields,
    message: `${rule} is broken.`,
    line: 3,
    column: 7,
    path: '/Invoice[1]',
})

const reportWith = (
    findings: readonly XmlInvoiceFinding[],
): XmlInvoiceValidationReport => ({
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
})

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
    expect(findingTargets(['BG-16'], means, headingIds)).toEqual([
        { title: 'Payment', headingId: 'heading-payment' },
    ])
    expect(
        findingTargets(['BG-16'], { ...means, paymentMeans: [] }, headingIds),
    ).toEqual([])
})

/** The verdict on the validation of `xml`. */
const verdictOf = async (xml: string) =>
    validationVerdict({
        status: 'ready',
        result: await validateXmlInvoice(xml),
    })

test('states each verdict in a sentence', async () => {
    expect(validationVerdict({ status: 'validating' })).toEqual({
        verdict: 'validating',
        summary: 'Validating the invoice…',
    })
    expect(validationVerdict({ status: 'failed' })).toEqual({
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
        validationVerdict({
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
    expect(validationVerdict({ status: 'ready', result: many }).summary).toBe(
        'Invalid: 1,000 errors, 2 warnings.',
    )
    expect(
        validationVerdict({
            status: 'ready',
            result: reportWith([finding('error', 'BR-01')]),
        }).summary,
    ).toBe('Invalid: 1 error.')
})

test('names the profile, the syntax and the rules that were checked', async () => {
    expect(validationDetails(await validateXmlInvoice(validXml()))).toEqual([
        { label: 'Profile', value: 'EN 16931' },
        { label: 'Syntax', value: 'Cross Industry Invoice (CII)' },
        { label: 'Rules', value: 'EN 16931' },
    ])
    expect(validationDetails(await validateXmlInvoice(invalidXml()))).toEqual([
        { label: 'Profile', value: 'XRECHNUNG' },
        { label: 'Syntax', value: 'UBL credit note' },
        { label: 'Rules', value: 'EN 16931 and XRechnung 3.0.2' },
    ])
    // MINIMUM is checked against no rules at all.
    expect(validationDetails(await validateXmlInvoice(minimumXml()))).toEqual([
        { label: 'Profile', value: 'MINIMUM' },
        { label: 'Syntax', value: 'Cross Industry Invoice (CII)' },
    ])
    expect(
        validationDetails({ ...reportWith([]), specificationId: 'urn:x' }),
    ).toContainEqual({ label: 'Profile', value: 'urn:x' })
    expect(validationDetails(reportWith([]))).toContainEqual({
        label: 'Profile',
        value: 'Unknown',
    })
    expect(validationDetails({ status: 'unsupported' })).toEqual([])
    const extended = await validateXmlInvoice(extendedXml())
    expect(extended).toMatchObject({ status: 'valid', profile: 'EXTENDED' })
})

test('lists the errors before the warnings and opens the first group', async () => {
    const view = await viewOf(invalidXml())
    const groups = findingGroups(await reportOf(invalidXml()), view, headingIds)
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
    expect(findingGroups(await reportOf(validXml()), view, headingIds)).toEqual(
        [],
    )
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
