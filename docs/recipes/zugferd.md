# ZUGFeRD and Factur-X invoices

A ZUGFeRD (2.1 and later) or Factur-X invoice is a PDF/A-3 file that shows the invoice and carries it as machine-readable XML (UN/CEFACT CII, for example the EN 16931 profile). RentnerPDF renders the visible invoice, on your existing stationery if you like, embeds the XML your billing system created and writes the Factur-X descriptor into the XMP metadata. It does not create or check the XML.

Verified in CI: the `Standards` workflow runs this recipe with the synthetic EN 16931 invoice in [`fixtures/zugferd/factur-x.xml`](../../fixtures/zugferd/factur-x.xml) on the stationery in [`fixtures/pdf/letterhead.pdf`](../../fixtures/pdf/letterhead.pdf) and validates the PDF and its XML with Mustang 2.26.0.

## The invoice

<!-- snippet: web/src/tests/docs/recipes/zugferd.tsx#invoice -->

```tsx
import { readFile, writeFile } from 'node:fs/promises'
import {
    createEngine,
    Document,
    Page,
    Table,
    Text,
    View,
    type TableColumn,
} from '@rentnerkev/pdf'

// The invoice XML from your billing system. RentnerPDF does not create or
// check it; it embeds the bytes as they are.
const xml = await readFile('factur-x.xml')
// The company's stationery, exported from any program with its fonts
// embedded. PDF/A draws it again with the engine's own operations.
const stationery = await readFile('letterhead.pdf')

interface Item {
    readonly description: string
    readonly quantity: string
    readonly cents: number
}

// The same lines and amounts as the XML.
const items: Item[] = [
    {
        description: 'IT-Wartungsvertrag Dezember 2026',
        quantity: '1',
        cents: 45000,
    },
    {
        description: 'Einrichtung Firewall, Stunden',
        quantity: '3 × 85,00 €',
        cents: 25500,
    },
]

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }
const columns = [
    { key: 'description', header: 'Leistung', width: '1fr' },
    { key: 'quantity', header: 'Menge', width: '32mm', align: 'right' },
    {
        key: 'cents',
        header: 'Netto',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Item>[]

const invoice = (
    <Document
        title="Rechnung RE-2026-0042"
        author="Muster IT GmbH"
        lang="de-DE"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'factur-x.xml',
                src: xml,
                mimeType: 'text/xml',
                description: 'Factur-X/ZUGFeRD invoice, profile EN 16931',
                relationship: 'Alternative',
                modificationDate: '2026-12-01T09:30:00+01:00',
            },
        ]}
        facturX={{ conformanceLevel: 'EN 16931' }}
    >
        <Page
            size="A4"
            letterhead={{ src: stationery }}
            className="px-[20mm] pt-[45mm] pb-[25mm] text-[10pt]"
        >
            <Text className="text-[8pt] text-gray-600">
                Muster IT GmbH · Musterstraße 1 · 12345 Musterstadt
            </Text>
            <Text className="mt-2">
                {'Beispiel AG\nBeispielweg 2\n54321 Beispielstadt'}
            </Text>
            <Text role="h1" className="mt-10 text-lg font-bold">
                Rechnung RE-2026-0042
            </Text>
            <Text className="mb-4">
                Rechnungsdatum 01.12.2026 · Leistungsdatum 30.11.2026 · Ihre
                Bestellung PO-2026-118
            </Text>
            <Table
                data={items}
                columns={columns}
                totals={{ label: 'Summe netto' }}
            />
            <View className="mt-2 ml-auto w-[80mm]">
                <View className="flex justify-between">
                    <Text>Umsatzsteuer 19 %</Text>
                    <Text>133,95 €</Text>
                </View>
                <View className="flex justify-between font-bold">
                    <Text>Rechnungsbetrag</Text>
                    <Text>838,95 €</Text>
                </View>
            </View>
            <Text className="mt-8">
                Zahlbar bis 15.12.2026 ohne Abzug auf IBAN DE02 1203 0000 0000
                2020 51.
            </Text>
            <Text className="mt-2 text-[8pt] text-gray-600">
                USt-IdNr. DE123456789
            </Text>
        </Page>
    </Document>
)

const engine = await createEngine()
await writeFile('RE-2026-0042.pdf', await engine.render(invoice))
```

The same props work with `@rentnerkev/pdf/react` and with the `document()` factory.

## The three props

| Prop                  | What it does                                                                                                                                                                                                                                                                                                                                                               |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `standard="pdf-a-3b"` | PDF/A-3 is the container ZUGFeRD and Factur-X require (`pdf-a-3u` and the tagged `pdf-a-3a` work too, also together with `pdf-ua-1`). The engine validates while writing and fails with `STANDARD_VIOLATION` instead of producing an invalid file. PDF/A needs `creationDate`; the engine never reads the clock.                                                           |
| `attachments`         | Embeds the XML as it is. ZUGFeRD 2.1+ and Factur-X name it `factur-x.xml` (the XRechnung profile in ZUGFeRD uses `xrechnung.xml`). PDF/A-3 needs `mimeType` and `description`; without `modificationDate` the file gets the document's `creationDate`.                                                                                                                     |
| `facturX`             | Writes `fx:DocumentType` (`INVOICE`), `fx:DocumentFileName`, `fx:Version` (`1.0`) and `fx:ConformanceLevel` with their PDF/A extension schema. `conformanceLevel` is the XML's profile: `MINIMUM`, `BASIC WL`, `BASIC`, `EN 16931`, `EXTENDED` or `XRECHNUNG`. For `XRECHNUNG`, set `documentFileName: 'xrechnung.xml'` and attach the XML under that name. Needs PDF/A-3. |

The descriptor is the same in every ZUGFeRD version from 2.1 and every Factur-X 1.0x version: their XMP namespace (`urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#`) and `fx:Version` `1.0` have not changed, so the version of your XML decides which ZUGFeRD version the file is.

`relationship` is the file's `/AFRelationship`. ZUGFeRD uses `Alternative` for the invoice profiles such as EN 16931; check the specification of your profile for the others (`MINIMUM` and `BASIC WL` are not complete invoices).

## Check the result

```sh
bun scripts/validate-pdf.ts --install
bun scripts/validate-pdf.ts --flavour 3b --zugferd
```

In this repository, the first command downloads veraPDF and Mustang with verified checksums, the second renders this recipe with the sample XML and validates it (Java 17 or later). For your own files: `java -jar Mustang-CLI-2.26.0.jar --action validate --source invoice.pdf` checks the PDF/A part and the XML (schema and EN 16931 rules).

## Limits

- The engine checks the PDF side only. Check the XML (schema, business rules, sums that match the visible invoice) in your billing system or with Mustang before rendering. Whether an invoice meets legal requirements, such as the German e-invoicing obligation, is outside what a PDF engine can check.
- ZUGFeRD 1.0 and 2.0 (`zugferd-invoice.xml` and their own XMP namespaces) are not supported; use ZUGFeRD 2.1 or later.
- Stationery from other programs works with the native engine: under PDF/A it draws the letterhead page again with its own drawing operations. Its text becomes vector outlines that cannot be searched or copied, which suits a letterhead, and its fonts must be embedded; export the stationery with embedded fonts, or a letterhead fails with `STANDARD_VIOLATION`.
- The WebAssembly engine (browsers, Cloudflare Workers, macOS) does not draw letterheads in documents with a standard, PDF/A or PDF/UA, and fails with `UNSUPPORTED_LETTERHEAD` instead of writing the invoice without its standard: render invoices on stationery with the native engine on a server (Node.js, Bun or Deno on Linux or Windows). Invoices without a letterhead work on both engines.
- Factur-X and ZUGFeRD require PDF/A-3: the engine refuses `facturX` with PDF/A-4. Order-X (purchase orders) is not supported.
