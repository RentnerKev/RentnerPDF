import { describe, expect, test } from 'bun:test'
import { pathToFileURL } from 'node:url'
import type {
    Invoice,
    InvoiceInput,
    InvoiceXmlOptions,
} from '../../../../web/src/invoice/Types/invoice.types.ts'
import type { XmlInvoiceValidation } from '../../../../web/src/invoice/Types/xml-invoice-validation.types.ts'
import { eInvoiceInput } from '../../lib/e-invoice.ts'
import { batchInvoice, batchScenario } from '../../lib/invoice-batch.ts'
import { localBuild } from '../../lib/local-build.ts'
import { massScenario } from '../../scenarios/load.ts'

/** The part of the built package that writes and validates invoice XML. */
interface InvoiceApi {
    createInvoice(input: InvoiceInput): Invoice
    invoiceToXml(invoice: Invoice, options: InvoiceXmlOptions): string
    validateXmlInvoice(xml: string): Promise<XmlInvoiceValidation>
}

const build = localBuild()

const loadInvoiceApi = async (): Promise<InvoiceApi> => {
    if (build === undefined) throw new Error('RentnerPDF is not built')
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    return (await import(pathToFileURL(build.entry).href)) as InvoiceApi
}

describe('S8 e-invoices', () => {
    test('map a batch invoice with placeholder parties and the printed lines', () => {
        const invoice = batchInvoice(41)
        const input = eInvoiceInput(invoice)
        expect(input).toMatchObject({
            number: 'RE-2026-00042',
            issueDate: '2026-11-30',
            dueDate: '2026-12-14',
            currency: 'EUR',
            seller: {
                name: 'Sample Supplier GmbH',
                address: {
                    line1: 'Example Street 1',
                    postalCode: '12345',
                    city: 'Sample City',
                    countryCode: 'DE',
                },
                vatId: 'DE000000000',
            },
            buyer: {
                id: 'K-10041',
                name: 'Customer 42 GmbH',
                vatId: 'DE000010041',
                address: { line1: 'Placeholder Road 42', countryCode: 'DE' },
            },
            payment: {
                iban: 'DE00000000000000000000',
                bic: 'SAMPDEXXXXX',
                reference: 'RE-2026-00042',
            },
        })
        expect(input.lines).toHaveLength(invoice.items.length)
        expect(input.lines[0]).toEqual({
            id: '1',
            name: invoice.items[0]?.description ?? '',
            quantity: String(invoice.items[0]?.quantity),
            unitCode: 'C62',
            unitPrice: ((invoice.items[0]?.unitPriceCents ?? 0) / 100).toFixed(
                2,
            ),
            tax: { category: 'S', rate: '19' },
        })
    })

    test('ask the RentnerPDF adapter for an embedded XML only when set', () => {
        expect(batchScenario(3).eInvoice).toBeUndefined()
        expect(batchScenario(3, true)).toEqual({
            ...batchScenario(3),
            eInvoice: true,
        })
    })

    // Every invoice an e-invoice batch renders must pass the full rules, and
    // its XML must carry the total the PDF prints.
    test.skipIf(build === undefined)(
        'yield valid Factur-X XML for every index of the e-invoice batch',
        async () => {
            const api = await loadInvoiceApi()
            const indices = Array.from(
                { length: massScenario.full.scalingBatch },
                (_, index) => index,
            )
            const failures = await Promise.all(
                indices.map(async (index) => {
                    const data = batchInvoice(index)
                    const invoice = api.createInvoice(eInvoiceInput(data))
                    const printed = batchScenario(index).view.totals.at(-1)?.[1]
                    const total = new Intl.NumberFormat('de-DE', {
                        style: 'currency',
                        currency: 'EUR',
                    }).format(Number(invoice.totals.payableAmount))
                    // invoiceToXml() throws INVOICE_INVALID for any error.
                    const xml = api.invoiceToXml(invoice, {
                        format: 'factur-x',
                    })
                    const validation = await api.validateXmlInvoice(xml)
                    const errors =
                        'findings' in validation
                            ? validation.findings.filter(
                                  ({ severity }) => severity === 'error',
                              )
                            : []
                    return validation.status === 'valid' &&
                        errors.length === 0 &&
                        total === printed
                        ? []
                        : [
                              `${data.number}: ${validation.status}, total ${total} vs ${printed}`,
                          ]
                }),
            )
            expect(failures.flat()).toEqual([])
        },
        300_000,
    )
})
