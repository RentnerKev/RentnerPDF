import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import {
    cenCii,
    cenUbl,
    kosit,
    xrechnung,
} from '../../../../scripts/standards/tools.ts'
import {
    createXmlInvoiceReport,
    validateXmlInvoice,
    type XmlInvoiceValidation,
} from '../../index.ts'
import {
    ruleReferences,
    validationNote,
} from '../../invoice/xml-invoice-report.ts'
import { packageVersion } from '../../package-version.ts'
import {
    extendedXml,
    invalidXml,
    minimumXml,
    validXml,
    warningXml,
} from '../react/Components/InvoiceView/invoice-validations.ts'

function sha256(text: string) {
    return createHash('sha256').update(text, 'utf8').digest('hex')
}

/** The report of the validation of `xml`. */
async function reportOf(xml: string, fileName?: string) {
    const validation = await validateXmlInvoice(xml)
    return createXmlInvoiceReport(validation, xml, { fileName })
}

/** The keys of a report, in the order that JSON writes them. */
const keys = [
    'format',
    'formatVersion',
    'generator',
    'file',
    'status',
    'message',
    'syntax',
    'profile',
    'specificationId',
    'rules',
    'errors',
    'warnings',
    'truncated',
    'unchecked',
    'findings',
    'note',
]

describe('createXmlInvoiceReport', () => {
    test('reports a valid invoice with what matches it to its file', async () => {
        const xml = validXml()
        const report = await reportOf(xml, 'factur-x.xml')
        expect(Object.keys(report)).toEqual(keys)
        expect(report).toEqual({
            format: 'rentnerpdf-invoice-validation',
            formatVersion: 1,
            generator: { name: 'RentnerPDF', version: packageVersion },
            file: {
                name: 'factur-x.xml',
                size: new TextEncoder().encode(xml).byteLength,
                sha256: sha256(xml),
            },
            status: 'valid',
            message: null,
            syntax: 'cii',
            profile: 'EN 16931',
            specificationId: 'urn:cen.eu:en16931:2017',
            rules: {
                checked: ['EN 16931'],
                reference: ruleReferences['EN 16931'],
            },
            errors: 0,
            warnings: 0,
            truncated: false,
            unchecked: [
                {
                    code: 'unused-elements',
                    message: expect.any(String),
                },
            ],
            findings: [],
            note: validationNote,
        })
    })

    test('lists every finding of an invalid invoice in its order', async () => {
        const xml = invalidXml()
        const validation = await validateXmlInvoice(xml)
        const report = await createXmlInvoiceReport(validation, xml)
        expect(report).toMatchObject({
            file: { name: null },
            status: 'invalid',
            syntax: 'ubl-credit-note',
            profile: 'XRECHNUNG',
            rules: {
                checked: ['EN 16931', 'XRechnung 3.0.2'],
                reference: ruleReferences['XRechnung 3.0.2'],
            },
            errors: 3,
            warnings: 1,
        })
        expect(report.findings.map(({ rule }) => rule)).toEqual([
            'UBL-SR-46',
            'UBL-SR-47',
            'BR-51',
            'BR-CO-03',
        ])
        // The findings as the validation has them, with their keys in order.
        expect(report.findings).toEqual(
            validation.status === 'invalid' ? [...validation.findings] : [],
        )
        expect(report.findings.map((finding) => Object.keys(finding))).toEqual(
            report.findings.map(() => [
                'rule',
                'severity',
                'fields',
                'line',
                'column',
                'path',
                'message',
            ]),
        )
        expect(report.findings.at(-1)).toMatchObject({
            rule: 'BR-CO-03',
            severity: 'error',
            fields: ['BT-7', 'BT-8'],
            path: '/CreditNote[1]',
        })
    })

    test('counts the warnings of a valid invoice', async () => {
        const report = await reportOf(warningXml(), 'RE-2026-0042.xml')
        expect(report).toMatchObject({
            status: 'valid',
            profile: 'XRECHNUNG',
            errors: 0,
            warnings: 1,
            findings: [{ rule: 'BR-CL-21', fields: ['BT-157-1'] }],
        })
    })

    test('says why an invoice is not validatable and checks no rules', async () => {
        const report = await reportOf(minimumXml())
        expect(report).toMatchObject({
            status: 'not-validatable',
            message:
                'The profile MINIMUM does not conform to EN 16931, so its rules do not apply.',
            syntax: 'cii',
            profile: 'MINIMUM',
            specificationId: 'urn:factur-x.eu:1p0:minimum',
            rules: { checked: [], reference: ruleReferences['EN 16931'] },
            errors: 0,
            warnings: 0,
            unchecked: [],
            findings: [],
        })
        expect(Object.keys(report)).toEqual(keys)
    })

    test('names what EXTENDED leaves unchecked', async () => {
        const report = await reportOf(extendedXml())
        expect(report.profile).toBe('EXTENDED')
        expect(report.unchecked.map(({ code }) => code)).toContain(
            'extended-rules',
        )
    })

    test('reports XML that is no invoice or cannot be read', async () => {
        for (const [xml, status, message] of [
            ['<svg xmlns="http://www.w3.org/2000/svg"/>', 'unsupported', null],
            ['<Invoice', 'unreadable', expect.any(String)],
        ] as const) {
            // eslint-disable-next-line no-await-in-loop -- One file after another.
            const report = await reportOf(xml)
            expect(Object.keys(report)).toEqual(keys)
            expect(report).toMatchObject({
                status,
                message,
                syntax: null,
                profile: null,
                specificationId: null,
                rules: { checked: [] },
                errors: 0,
                warnings: 0,
                findings: [],
            })
        }
    })

    test('writes the same JSON for the same input, from bytes or text', async () => {
        const xml = invalidXml()
        const validation = await validateXmlInvoice(xml)
        const options = { fileName: 'CN-2026-0010.xml' }
        const texts = await Promise.all(
            [xml, new TextEncoder().encode(xml), xml].map(async (input) =>
                JSON.stringify(
                    await createXmlInvoiceReport(validation, input, options),
                    null,
                    2,
                ),
            ),
        )
        expect(new Set(texts).size).toBe(1)
        // A report holds no time or other state of its run.
        expect(texts[0]).not.toMatch(/\d{4}-\d{2}-\d{2}T/)
    })

    test('hashes text as UTF-8 and copies the findings', async () => {
        const xml = validXml().replace('</rsm:', '<!-- Müller € --></rsm:')
        const validation = await validateXmlInvoice(xml)
        const report = await createXmlInvoiceReport(validation, xml)
        expect(report.file).toEqual({
            name: null,
            size: Buffer.byteLength(xml, 'utf8'),
            sha256: sha256(xml),
        })
        const invalid = await validateXmlInvoice(invalidXml())
        const copied = await createXmlInvoiceReport(invalid, invalidXml())
        if (invalid.status !== 'invalid') throw new Error('Expected findings')
        expect(copied.findings[0]).not.toBe(invalid.findings[0])
        expect(copied.findings[0]!.fields).not.toBe(invalid.findings[0]!.fields)
    })

    test('names the validators that CI pins and the note of the tab', () => {
        expect(ruleReferences).toEqual({
            'EN 16931': `KoSIT Validator ${kosit.version}, CEN validation artefacts ${cenCii.version}`,
            'XRechnung 3.0.2': `KoSIT Validator ${kosit.version}, XRechnung configuration ${xrechnung.version}`,
        })
        expect(cenUbl.version).toBe(cenCii.version)
        expect(validationNote).toContain('not a legal or tax assessment')
    })

    test('takes each result type of validateXmlInvoice()', async () => {
        const results: XmlInvoiceValidation[] = [
            { status: 'unsupported' },
            {
                status: 'unreadable',
                reason: 'limit',
                message: 'The XML is too deep',
            },
        ]
        const reports = await Promise.all(
            results.map((result) => createXmlInvoiceReport(result, '')),
        )
        expect(
            reports.map(({ status, message, file }) => [status, message, file]),
        ).toEqual([
            ['unsupported', null, { name: null, size: 0, sha256: sha256('') }],
            [
                'unreadable',
                'The XML is too deep',
                { name: null, size: 0, sha256: sha256('') },
            ],
        ])
    })
})
