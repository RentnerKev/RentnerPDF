# ZUGFeRD and Factur-X invoices

A ZUGFeRD (2.1 or later) or Factur-X invoice is a PDF/A-3 file with a visible invoice and a machine-readable XML attachment. Use the experimental `createInvoice()` API to calculate the amounts once. The invoice components and the XML serializer use the same immutable model.

The `Standards` workflow renders this example on [sample stationery](../../fixtures/pdf/letterhead.pdf) and checks the resulting PDF and XML with Mustang.

## The invoice

<!-- snippet: web/src/tests/docs/recipes/zugferd.tsx#invoice -->

```tsx
import { readFile, writeFile } from 'node:fs/promises'
import {
    createEngine,
    createInvoice,
    Document,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTotals,
    Page,
    Text,
    View,
} from '@rentnerkev/pdf'

const stationery = await readFile('letterhead.pdf')
const vat = { category: 'S', rate: '19' } as const

const invoice = createInvoice({
    number: 'RE-2026-0042',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    deliveryDate: '2026-11-30',
    currency: 'EUR',
    seller: {
        name: 'Muster IT GmbH',
        address: {
            line1: 'Musterstraße 1',
            postalCode: '12345',
            city: 'Musterstadt',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
    },
    buyer: {
        name: 'Beispiel AG',
        address: {
            line1: 'Beispielweg 2',
            postalCode: '54321',
            city: 'Beispielstadt',
            countryCode: 'DE',
        },
    },
    buyerReference: 'PO-2026-118',
    lines: [
        {
            name: 'IT-Wartungsvertrag Dezember 2026',
            quantity: '1',
            unitCode: 'C62',
            unitPrice: '450.00',
            tax: vat,
        },
        {
            name: 'Einrichtung Firewall',
            quantity: '3',
            unitCode: 'HUR',
            unitPrice: '85.00',
            tax: vat,
        },
    ],
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Zahlbar ohne Abzug.',
})

const document = (
    <Document
        title={`Rechnung ${invoice.number}`}
        lang="de-DE"
        creationDate="2026-12-01T09:30:00+01:00"
        eInvoice={{ invoice, profile: 'EN 16931' }}
    >
        <Page
            size="A4"
            letterhead={{ src: stationery }}
            className="px-[20mm] pt-[35mm] pb-[25mm] text-[10pt]"
        >
            <InvoiceParty party="seller" className="mb-2" />
            <InvoiceParty party="buyer" />
            <Text role="h1" className="mt-4 text-lg font-bold">
                Rechnung {invoice.number}
            </Text>
            <View className="flex flex-row gap-2">
                <Text>Rechnungsdatum</Text>
                <InvoiceDate />
            </View>
            <View className="flex flex-row gap-2">
                <Text>Leistungsdatum</Text>
                <InvoiceDate field="deliveryDate" />
            </View>
            <Text className="mb-4">Ihre Referenz {invoice.buyerReference}</Text>
            <InvoiceLines />
            <InvoiceTotals className="mt-2 ml-auto w-[80mm]" />
            <InvoicePaymentTerms className="mt-4" />
            <InvoiceNotes />
        </Page>
    </Document>
)

using engine = await createEngine()
const result = await engine.renderDetailed(document)
await writeFile('RE-2026-0042.pdf', result.pdf)
```

## Output options

Set `eInvoice={{ invoice, profile: 'EN 16931' }}` on the JSX or React `Document`. It sets PDF/A-3b by default and preserves an explicit `standard="pdf-a-3u"`. It embeds `factur-x.xml` with the `Alternative` relationship and writes the Factur-X XMP metadata. Supply a `creationDate` for PDF/A.

Choose `profile: 'XRECHNUNG'` for a PDF/A-3 file containing `xrechnung.xml` in CII syntax. To generate standalone XML, call `invoiceToXml(invoice, { format })` with `'factur-x'`, `'xrechnung-cii'` or `'xrechnung-ubl'`. XRechnung needs a buyer reference, seller contact, electronic addresses for both parties and payment instructions.

For XML from another system, use `attachments` and `facturX` on their own with PDF/A-3. [Sample external Factur-X XML](../../fixtures/zugferd/factur-x.xml)

The PDF viewer can [show the data of such an invoice](../usage.md#invoice-data) beside its pages.

## Uploaded invoices

On a server, `getInvoiceFile()` returns the name and the original bytes of the XML in a Factur-X or ZUGFeRD PDF, or `undefined` for any other PDF. It finds the file like the viewer does and does not check the XML. The function is experimental.

<!-- snippet: web/src/tests/docs/recipes/zugferd-upload.ts#upload -->

```ts
import { getInvoiceFile } from '@rentnerkev/pdf'

/** The XML of a Factur-X or ZUGFeRD PDF, or undefined for any other PDF. */
export async function readInvoiceXml(
    upload: Uint8Array,
): Promise<string | undefined> {
    const invoice = await getInvoiceFile(upload)
    return invoice && new TextDecoder().decode(invoice.xml)
}
```

`engine.getInvoiceFile()` and the worker engine of `createWorkerEngine()` have the method too, with a `signal` option. A damaged or encrypted file rejects with `UNSUPPORTED_PDF`. The [limits](../usage.md#resource-limits) `maxAssetBytes` and `maxLetterheadParseBytes` apply to the size of the file and the work of reading its files.

The experimental `validateXmlInvoice()` checks such XML against the rules of its profile: the schema structure, the syntax binding, the business rules of EN 16931 with their code lists and, for XRechnung, the rules of XRechnung 3.0.2. Each finding names its rule, such as `BR-CO-10`, the business terms and the line, column and path in the XML. The [usage guide](../usage.md#validate-invoice-xml) lists what it checks.

<!-- snippet: web/src/tests/docs/recipes/zugferd-validate.ts#validate -->

```ts
import { validateXmlInvoice } from '@rentnerkev/pdf'

/** The errors of an invoice's XML, empty when it is valid. */
export async function invoiceErrors(
    xml: string | Uint8Array,
): Promise<string[]> {
    const validation = await validateXmlInvoice(xml)
    switch (validation.status) {
        case 'valid':
        case 'invalid':
            return validation.findings
                .filter((finding) => finding.severity === 'error')
                .map(
                    ({ rule, line, column, message }) =>
                        `${rule} at ${line}:${column}: ${message}`,
                )
        case 'not-validatable':
        case 'unreadable':
            return [validation.message]
        case 'unsupported':
            return ['The XML is no invoice of EN 16931.']
    }
}
```

## Amounts and validation

- Supply non-negative decimal strings for quantities, unit prices, VAT rates and allowances. Use positive quantities and represent credits with `type: 'credit-note'`. Line net amounts and VAT breakdown amounts round half up to two decimals. The invoice totals sum those rounded values and deduct document-level allowances before VAT.
- Use `S` for standard-rated VAT, `Z` for zero-rated VAT, `E` for exempt VAT and `AE` for reverse charge. Provide an exemption reason or reason code for `E`. Reverse-charge invoices need the seller's tax identifier and a buyer VAT or legal registration identifier.
- `validateInvoice(invoice, { profile })` returns the locally checked rule violations of an `Invoice` object with paths and messages, before RentnerPDF writes its XML. Output functions report a failing rule in `RentnerPdfError.details.rule` with code `INVOICE_INVALID`. `validateXmlInvoice(xml)` checks XML itself, from RentnerPDF or any other producer, with the full rules and code lists; the reference validators remain the authority for generated documents.

```sh
bun scripts/validate-pdf.ts --install
bun scripts/validate-pdf.ts --flavour 3b --zugferd
bun scripts/validate-pdf.ts --e-invoices
```

These repository commands install the pinned validators and check the recipe and representative invoices with veraPDF, Mustang and KoSIT. Java 25 is the CI runtime.

## Stationery

Use the native engine to render PDF/A on imported stationery. Its fonts must be embedded. The native engine redraws the stationery, including its text as vector outlines. Invoices without stationery work with both the native and WebAssembly engines.
