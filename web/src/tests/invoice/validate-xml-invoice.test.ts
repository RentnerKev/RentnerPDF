import { describe, expect, test } from 'bun:test'
import {
    invoiceToXml,
    validateXmlInvoice,
    type XmlInvoiceValidation,
    type XmlInvoiceValidationReport,
} from '../../index.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

function reportOf(
    validation: XmlInvoiceValidation,
): XmlInvoiceValidationReport {
    if (validation.status !== 'valid' && validation.status !== 'invalid')
        throw new Error(JSON.stringify(validation))
    return validation
}

const [sample] = eInvoiceSamples()
const facturX = invoiceToXml(sample!.invoice, { format: 'factur-x' })
const xrechnungUbl = invoiceToXml(sample!.invoice, { format: 'xrechnung-ubl' })

describe('the validation of invoice XML', () => {
    test('finds the invoices of the package valid', async () => {
        const cii = reportOf(await validateXmlInvoice(facturX))
        expect(cii).toMatchObject({
            status: 'valid',
            syntax: 'cii',
            profile: 'EN 16931',
            specificationId: 'urn:cen.eu:en16931:2017',
            rules: 'EN 16931',
            truncated: false,
        })
        expect(
            cii.findings.filter(({ severity }) => severity === 'error'),
        ).toEqual([])
        expect(cii.unchecked.map(({ code }) => code)).toEqual([
            'unused-elements',
        ])
        const ubl = reportOf(
            await validateXmlInvoice(new TextEncoder().encode(xrechnungUbl)),
        )
        expect(ubl).toMatchObject({
            status: 'valid',
            syntax: 'ubl-invoice',
            profile: 'XRECHNUNG',
            rules: 'XRechnung 3.0.2',
        })
    })

    test('reports a broken rule with its fields and position', async () => {
        const xml = facturX.replace(
            /<ram:SellerTradeParty><ram:Name>[^<]*<\/ram:Name>/,
            '<ram:SellerTradeParty><ram:Name> </ram:Name>',
        )
        const report = reportOf(await validateXmlInvoice(xml))
        expect(report.status).toBe('invalid')
        const finding = report.findings.find(({ rule }) => rule === 'BR-06')
        expect(finding).toMatchObject({
            severity: 'error',
            fields: ['BT-27'],
            path: '/rsm:CrossIndustryInvoice[1]',
        })
        expect(finding!.line).toBeGreaterThanOrEqual(1)
        expect(finding!.column).toBeGreaterThanOrEqual(1)
        expect(finding!.message).toContain('seller name')
    })

    test('does not validate MINIMUM and BASIC WL', async () => {
        const minimum = facturX.replace(
            'urn:cen.eu:en16931:2017',
            'urn:factur-x.eu:1p0:minimum',
        )
        expect(await validateXmlInvoice(minimum)).toMatchObject({
            status: 'not-validatable',
            syntax: 'cii',
            profile: 'MINIMUM',
            specificationId: 'urn:factur-x.eu:1p0:minimum',
        })
    })

    test('passes on what the reader does not read', async () => {
        expect(await validateXmlInvoice('<a/>')).toEqual({
            status: 'unsupported',
        })
        expect(await validateXmlInvoice('<a>')).toMatchObject({
            status: 'unreadable',
            reason: 'syntax',
        })
        expect(
            await validateXmlInvoice(facturX, {
                limits: { maxInputBytes: 10 },
            }),
        ).toMatchObject({ status: 'unreadable', reason: 'limit' })
        await expect(
            validateXmlInvoice(facturX, { limits: { maxDepth: -1 } }),
        ).rejects.toThrow(TypeError)
    })
})
