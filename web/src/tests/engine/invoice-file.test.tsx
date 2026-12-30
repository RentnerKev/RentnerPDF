// The invoice XML of a PDF on both backends (#375): they find the same file,
// return its original bytes and refuse the same input. The search itself is
// tested in `core/tests/invoice_file.rs` and `core/tests/viewer_invoice.rs`.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    getInvoiceFile,
    type InvoiceFile,
    invoiceToXml,
    Page,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { fixture, pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

const engines: Engine[] = await Promise.all(
    (['native', 'wasm'] as const).map((backend) => createEngine({ backend })),
)
const [engine] = engines as [Engine, Engine]

/** The XML of the viewer's invoice fixture (#320). */
const fixtureXml = fixture('zugferd/factur-x.xml')

/** The fixture as a Factur-X PDF, with another attachment before it. */
const facturX = await engine.render(
    <Document
        title="Invoice"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'terms.txt',
                src: 'Terms',
                mimeType: 'text/plain',
                description: 'Terms',
            },
            {
                name: 'factur-x.xml',
                src: fixtureXml,
                mimeType: 'text/xml',
                description: 'Factur-X invoice',
                relationship: 'Alternative',
            },
        ]}
        facturX={{ conformanceLevel: 'EN 16931' }}
    >
        <Page>
            <Text>Invoice</Text>
        </Page>
    </Document>,
)

/** The file both backends find, which must be the same. */
async function found(pdf: Uint8Array): Promise<InvoiceFile | undefined> {
    const [native, wasm] = await Promise.all(
        engines.map((each) => each.getInvoiceFile(pdf)),
    )
    expect(wasm?.name).toBe(native?.name)
    if (native !== undefined && wasm !== undefined) {
        expect(Buffer.compare(native.xml, wasm.xml)).toBe(0)
        for (const { xml } of [native, wasm]) {
            expect(xml.buffer).toBeInstanceOf(ArrayBuffer)
        }
    }
    return native
}

function text(bytes: Uint8Array): string {
    return new TextDecoder().decode(bytes)
}

describe('getInvoiceFile', () => {
    test('reads the XML of the fixture byte for byte', async () => {
        const file = await found(facturX)
        expect(file?.name).toBe('factur-x.xml')
        expect(Buffer.compare(file!.xml, fixtureXml)).toBe(0)
    })

    test('reads the invoices that the Standards workflow checks', async () => {
        for (const { name, invoice, document } of eInvoiceSamples()) {
            // eslint-disable-next-line no-await-in-loop -- one sample at a time
            const file = await found(await engine.render(document))
            expect(file?.name, name).toBe('factur-x.xml')
            expect(text(file!.xml), name).toBe(
                invoiceToXml(invoice, { format: 'factur-x' }),
            )
        }
        const [{ invoice }] = eInvoiceSamples() as [
            ReturnType<typeof eInvoiceSamples>[number],
        ]
        const xRechnung = await engine.render(
            <Document
                title="XRechnung"
                creationDate="2026-12-01T09:30:00+01:00"
                eInvoice={{ invoice, profile: 'XRECHNUNG' }}
            >
                <Page>
                    <Text>XRechnung</Text>
                </Page>
            </Document>,
        )
        const file = await found(xRechnung)
        expect(file?.name).toBe('xrechnung.xml')
        expect(text(file!.xml)).toBe(
            invoiceToXml(invoice, { format: 'xrechnung-cii' }),
        )
    })

    test('other PDFs have no invoice', async () => {
        const plain = await engine.render(
            <Document
                attachments={[
                    { name: 'data.xml', src: '<data/>', mimeType: 'text/xml' },
                ]}
            >
                <Page>
                    <Text>No invoice</Text>
                </Page>
            </Document>,
        )
        for (const pdf of [
            plain,
            fixture('pdf/letterhead.pdf'),
            fixture('pdf/letterhead-features.pdf'),
            fixture('pdf/viewer-form.pdf'),
        ]) {
            // eslint-disable-next-line no-await-in-loop -- one PDF at a time
            expect(await found(pdf)).toBeUndefined()
        }
    })

    test('the default engine reads an ArrayBuffer and leaves it alone', async () => {
        const buffer = facturX.slice().buffer
        const file = await getInvoiceFile(buffer)
        expect(file?.name).toBe('factur-x.xml')
        expect(Buffer.compare(file!.xml, fixtureXml)).toBe(0)
        expect(Buffer.compare(new Uint8Array(buffer), facturX)).toBe(0)
    })

    test('refuses files it cannot read and files beyond the limits', async () => {
        const encrypted = new Uint8Array(
            Buffer.from(
                pdfText(facturX).replace(
                    '/Root ',
                    '/Encrypt<</Filter/Standard/V 1/R 2/O()/U()/P -44>>/Root ',
                ),
                'latin1',
            ),
        )
        for (const each of engines) {
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            const errors = await Promise.all(
                [
                    fixture('images/rgb.png'),
                    facturX.subarray(0, 40),
                    encrypted,
                ].map((file) => settle(each.getInvoiceFile(file))),
            )
            expect(errors.map((error) => (error as Error).message)).toEqual([
                'the file is not a PDF',
                'the PDF is damaged and cannot be read',
                'the PDF is encrypted: the files of protected documents are not read',
            ])
            for (const error of errors) {
                expect(error).toBeInstanceOf(RentnerPdfError)
                expect(error).toMatchObject({ code: 'UNSUPPORTED_PDF' })
            }
            expect(
                errors.map((error) => (error as RentnerPdfError).details),
            ).toEqual([undefined, undefined, { reason: 'encrypted' }])
        }
        const limited = await Promise.all(
            (['native', 'wasm'] as const).flatMap((backend) =>
                [{ maxAssetBytes: 100 }, { maxLetterheadParseBytes: 4096 }].map(
                    async (limits) => {
                        await using small = await createEngine({
                            backend,
                            limits,
                        })
                        // Awaited here: the engine closes with this scope.
                        return await settle(small.getInvoiceFile(facturX))
                    },
                ),
            ),
        )
        for (const [index, error] of limited.entries()) {
            expect(error).toMatchObject({
                code: 'LIMIT_EXCEEDED',
                message: expect.stringContaining(
                    index % 2 === 0
                        ? 'maxAssetBytes'
                        : 'maxLetterheadParseBytes',
                ),
            })
        }
        expect(
            await settle(engine.getInvoiceFile('file.pdf' as never)),
        ).toBeInstanceOf(TypeError)
    })

    test('stops with its signal and with the engine', async () => {
        const reason = new Error('the upload was cancelled')
        for (const backend of ['native', 'wasm'] as const) {
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            const closing = await createEngine({ backend })
            const signal = AbortSignal.abort(reason)
            expect(
                // eslint-disable-next-line no-await-in-loop
                await settle(closing.getInvoiceFile(facturX, { signal })),
            ).toMatchObject({ code: 'ABORTED', cause: reason })
            // eslint-disable-next-line no-await-in-loop
            await closing.close()
            expect(
                // eslint-disable-next-line no-await-in-loop
                await settle(closing.getInvoiceFile(facturX)),
            ).toMatchObject({ code: 'ENGINE_CLOSED' })
        }
        const controller = new AbortController()
        const running = settle(
            engine.getInvoiceFile(facturX, { signal: controller.signal }),
        )
        controller.abort(reason)
        expect(await running).toMatchObject({ code: 'ABORTED', cause: reason })
    })
})
