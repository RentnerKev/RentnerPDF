// What the functions for received invoices take as XML: text, bytes and the
// ArrayBuffer of an upload.
import { describe, expect, test } from 'bun:test'
import {
    createXmlInvoiceReport,
    readXmlInvoice,
    renderXmlInvoice,
    validateXmlInvoice,
    type XmlInvoiceSource,
} from '../../index.ts'
import { fixture } from '../fixtures.ts'

const bytes = fixture('e-invoices/all-fields-credit-note.cii.xml')
const text = new TextDecoder().decode(bytes)
const file = new File([text], 'invoice.xml')

/** What each function makes of `xml`; the text of the PDF stands for it. */
async function results(xml: XmlInvoiceSource) {
    const [reading, validation, pdf] = await Promise.all([
        readXmlInvoice(xml),
        validateXmlInvoice(xml),
        renderXmlInvoice(xml, { fileName: 'invoice.xml' }),
    ])
    const report = await createXmlInvoiceReport(validation, xml)
    return { reading, validation, report, size: pdf.byteLength }
}

describe('the XML of a received invoice', () => {
    test('can be text, bytes or an ArrayBuffer', async () => {
        const expected = await results(text)
        expect(expected.reading.status).toBe('ready')
        expect(expected.report.file.size).toBe(bytes.byteLength)
        expect(await results(bytes)).toEqual(expected)
        expect(await results(await file.arrayBuffer())).toEqual(expected)
    })

    test('counts only the bytes of a view', async () => {
        const larger = new Uint8Array(bytes.byteLength + 20).fill(32)
        larger.set(bytes, 10)
        const view = larger.subarray(10, 10 + bytes.byteLength)
        expect(await readXmlInvoice(view)).toEqual(await readXmlInvoice(text))
    })

    test.each([undefined, null, 42, {}, file])(
        '%p is an error of the caller',
        async (wrong) => {
            const xml = wrong as XmlInvoiceSource
            const error = expect.objectContaining({
                name: 'TypeError',
                message:
                    'The invoice XML must be a string, a Uint8Array or an ArrayBuffer',
            })
            const validation = await validateXmlInvoice(text)
            for (const run of [
                () => readXmlInvoice(xml),
                () => validateXmlInvoice(xml),
                () => renderXmlInvoice(xml, { fileName: 'invoice.xml' }),
                () => createXmlInvoiceReport(validation, xml),
            ])
                // eslint-disable-next-line no-await-in-loop -- one function at a time
                expect(await run().catch((cause: unknown) => cause)).toEqual(
                    error,
                )
        },
    )
})
