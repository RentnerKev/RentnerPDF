# ZUGFeRD, Factur-X and XRechnung

A ZUGFeRD (2.1 or later) or Factur-X invoice is a PDF/A-3 file with a visible invoice and a machine-readable XML attachment; an XRechnung is usually the XML alone. This recipe writes such invoices and, on a server, reads, validates and prints the ones you receive. [E-invoices in the viewer](invoice-viewer.md) shows them in the browser. The [support table](../usage.md#e-invoice-support) lists the profiles and versions, and what the checks do not cover.

## The invoice

`createInvoice()` calculates the amounts once, and `<InvoiceDocument>` is the whole invoice: its pages and its XML use the same immutable model. Both are [experimental](../usage.md#experimental-apis) until v1.6.0.

The `Standards` workflow renders this example on [sample stationery](../../fixtures/pdf/letterhead.pdf) and checks the resulting PDF and XML with Mustang.

<!-- snippet: web/src/tests/docs/recipes/zugferd.tsx#invoice -->

```tsx
import { writeFile } from 'node:fs/promises'
import {
    createEngine,
    createInvoice,
    file,
    InvoiceDocument,
} from '@rentnerkev/pdf'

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
    tax: 19,
    lines: [
        {
            name: 'IT-Wartungsvertrag Dezember 2026',
            quantity: 1,
            unitPrice: 450,
        },
        {
            name: 'Einrichtung Firewall',
            quantity: 3,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Zahlbar ohne Abzug.',
})

const document = (
    <InvoiceDocument
        invoice={invoice}
        letterhead={file('letterhead.pdf')}
        intro="Vielen Dank für Ihren Auftrag. Wir berechnen Ihnen:"
    />
)

using engine = await createEngine()
const result = await engine.renderDetailed(document)
await writeFile('RE-2026-0042.pdf', result.pdf)
```

- `tax: 19` is the VAT of every line, allowance and charge that has none of its own. A line with another rate sets `tax` itself, such as `tax: 7`. Sales without VAT have [names](#vat-categories), such as `tax: 'reverse-charge'`.
- Quantities, prices, rates and amounts are numbers or decimal strings, as [Amounts and validation](#amounts-and-validation) describes.
- [The page](#the-page) takes a logo instead of the letterhead, your own texts and colors. For a layout of your own, use the [single components](#a-layout-of-your-own).
- `unit` is what the quantity counts, such as `'hour'`, `'piece'` or `'kg'` ([all units](#units)). Without it, a line counts in units of one.
- A wrong value fails with a message that says what is expected, together with [every other mistake](#mistakes-in-an-invoice).

### The page

`<InvoiceDocument>` places the address for the window of an envelope (DIN 5008, form B) with the line of the sender above it, and the number, the dates and every reference of the invoice beside it. The lines, the totals, the payment terms and the notes follow. A long invoice repeats the header of the lines on every page, numbers its pages and keeps the totals together. A transfer in euros has a [QR code](#qr-code-for-the-transfer) that fills in the transfer.

| Property                          | What it does                                                                                                    |
| --------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `invoice`                         | The invoice from `createInvoice()`                                                                              |
| `letterhead`                      | Your stationery on every page, such as `file('letterhead.pdf')`                                                 |
| `logo`                            | An image or SVG at the top right of the first page, for invoices without a letterhead                           |
| `intro`, `outro`                  | Text or elements above the lines and at the end                                                                 |
| `lang`                            | The language of the labels: German for a buyer in Germany, Austria or Liechtenstein, and English for all others |
| `profile`                         | `'EN 16931'`, or `'XRECHNUNG'` ([output options](#output-options))                                              |
| `className`                       | Classes of the pages, such as `font-serif`                                                                      |
| `classNames`                      | Classes of the `title`, the `lines`, their `header` and the `totals`                                            |
| `title`, `author`, `attachments`… | The properties of a `Document`; the title is the type and the number, the author is the seller                  |

Without a `letterhead`, the page shows the name of the seller at the top and the address, the contact and the tax numbers at the bottom. With one, it leaves 45 mm at the top and 30 mm at the bottom of every page for the print; `className="pb-[40mm]"` leaves more at the bottom. In browsers, use a `logo`: the WebAssembly engine cannot draw a letterhead in an e-invoice.

<!-- snippet: web/src/tests/docs/recipes/zugferd-own-layout.tsx#logo -->

```tsx
<InvoiceDocument
    invoice={invoice}
    logo={file('logo.svg')}
    outro="Mit freundlichen Grüßen"
    classNames={{
        title: 'text-teal-700',
        header: 'bg-teal-700 text-white',
    }}
/>
```

Your classes come after those of the page and replace them where both set the same property. The layout, the spacing and the wording may change in minor versions.

`invoiceDocument({ invoice })` returns the same document in files without JSX, and `<InvoiceDocument>` from `@rentnerkev/pdf/react` is the component for React.

### A layout of your own

The parts of an invoice are components too. `eInvoice` on the `Document` gives them the invoice and adds its XML:

<!-- snippet: web/src/tests/docs/recipes/zugferd-own-layout.tsx#own-layout -->

```tsx
import {
    Document,
    file,
    type Invoice,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTitle,
    InvoiceTotals,
    Page,
    Text,
    View,
} from '@rentnerkev/pdf'

export function OwnInvoice({ invoice }: { readonly invoice: Invoice }) {
    return (
        <Document
            title={`Rechnung ${invoice.number}`}
            lang="de-DE"
            eInvoice={invoice}
        >
            <Page
                size="A4"
                letterhead={file('letterhead.pdf')}
                className="px-[20mm] pt-[35mm] pb-[25mm] text-[10pt]"
            >
                <InvoiceParty party="seller" className="mb-2" />
                <InvoiceParty party="buyer" />
                <InvoiceTitle className="mt-4 text-lg font-bold" />
                <View className="flex flex-row gap-2">
                    <Text>Rechnungsdatum</Text>
                    <InvoiceDate />
                </View>
                <Text className="mb-4">
                    Ihre Referenz {invoice.buyerReference}
                </Text>
                <InvoiceLines />
                <InvoiceTotals className="mt-2 ml-auto w-[80mm]" />
                <InvoicePaymentTerms className="mt-4" />
                <InvoiceNotes />
            </Page>
        </Document>
    )
}
```

[What the components show](#what-the-components-show) describes each of them.

### Units

The editor completes the names:

| Units               | `unit`                                                                |
| ------------------- | --------------------------------------------------------------------- |
| Pieces              | `unit` (without a `unit` as well), `piece`, `set`, `pair`, `lump-sum` |
| Time                | `second`, `minute`, `hour`, `day`, `week`, `month`, `year`            |
| Weight and energy   | `g`, `kg`, `t`, `kWh`                                                 |
| Length, area, space | `mm`, `cm`, `m`, `km`, `m2`, `m3`, `ml`, `l`                          |
| Share               | `percent`                                                             |

Every other unit has a code of UN/ECE Recommendation 20 or 21, such as `unitCode: 'NAR'` for the number of articles ([complete list](https://docs.peppol.eu/poacc/billing/3.0/codelist/UNECERec20/)). The units above have codes too, for example `unitCode: 'HUR'` for hours, which the finished invoice and the XML contain.

## Discounts, charges and a down payment

A line can have `allowances`, such as a discount, and `charges`, such as a surcharge. The invoice has both too, for example for shipping. `prepaidAmount` is what the buyer has already paid:

<!-- snippet: web/src/tests/docs/recipes/zugferd-down-payment.ts#down-payment -->

```ts
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

/** The invoice for an order whose down payment has arrived. */
export function finalInvoice(order: Omit<InvoiceInput, 'lines'>) {
    return createInvoice({
        ...order,
        lines: [
            {
                name: 'Einrichtung Firewall',
                quantity: 3,
                unit: 'hour',
                unitPrice: 85,
                allowances: [{ percentage: 10, reason: 'Treuerabatt' }],
            },
        ],
        charges: [{ amount: 6.9, reason: 'Versand' }],
        prepaidAmount: 50,
    })
}
```

With the `tax` of 19 percent from above, `<InvoiceLines>` shows "Treuerabatt 10 %: -25,50 €" below the name of the line and 229,50 € as its net amount. `<InvoiceTotals>` shows:

| Row              | Amount   |
| ---------------- | -------- |
| Positionssumme   | 229,50 € |
| Versand          | 6,90 €   |
| Summe ohne USt.  | 236,40 € |
| USt. 19 %        | 44,92 €  |
| Summe inkl. USt. | 281,32 € |
| Vorauszahlung    | 50,00 €  |
| Zahlbetrag       | 231,32 € |

- An entry of a line has either an `amount` or a `percentage` of the quantity times the unit price. That amount is rounded to two decimals before the percentage is taken, and the result is rounded as well. Several percentages do not build on each other. The XML contains the percentage, its base and the amount.
- An entry of the invoice has an `amount` and can have a `tax` of its own. With several VAT rates, add one entry for each rate.
- A charge needs a `reason` or a `reasonCode` of the list UNTDID 7161. An allowance without a reason gets the code `95`, which means a discount.
- The allowances of a line cannot exceed its amount with its charges, and those of the invoice cannot exceed the amount in their VAT rate.
- `prepaidAmount` includes VAT. It changes the amount due, but not the VAT of the invoice. Above the total, the amount due is negative, as EN 16931 allows.
- `createInvoice()` does not split the down payment into net amount and VAT. If you have already sent an invoice with VAT for it, the final invoice may have to deduct both, in Germany by § 14 (5) UStG. Have a tax adviser check how your invoices show this.

## VAT categories

A number is the rate of the VAT in percent. Sales without VAT have a name, because each of them needs other data:

| `tax`                        | Code | For                                                                 | What the invoice needs                                                                                                             |
| ---------------------------- | ---- | ------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| A rate above 0, such as `19` | `S`  | VAT at this rate                                                    | The seller's `vatId` or `taxRegistrationId`                                                                                        |
| `'zero-rated'`               | `Z`  | Goods and services with a zero rate                                 | The same                                                                                                                           |
| `'exempt'`                   | `E`  | Exemptions                                                          | The same, and an `exemptionReason` or its code                                                                                     |
| `'reverse-charge'`           | `AE` | Reverse charge                                                      | The same, and the buyer's `vatId` or `legalRegistrationId`                                                                         |
| `'intra-community-supply'`   | `K`  | Intra-community supplies: goods for companies in other EU countries | The `vatId` of both parties, `deliveryDate` or `invoicingPeriod`, and `delivery` with the address, even if it is that of the buyer |
| `'export'`                   | `G`  | Exports to countries outside the EU                                 | The seller's `vatId`                                                                                                               |
| `'outside-scope'`            | `O`  | Sales outside the scope of VAT                                      | No `vatId` of either party, and no other category in the same invoice. The seller has an `id` or `legalRegistrationId` instead     |

A reason stands beside the name: `tax: { category: 'exempt', exemptionReason: 'Steuerfrei nach § 4 Nr. 21 UStG' }`. The codes work as well, for example `tax: { category: 'S', rate: 19 }`. `tax: 0` fails and lists the names.

An invoice for goods that go to a company in Austria:

<!-- snippet: web/src/tests/docs/recipes/zugferd-eu-delivery.ts#eu-delivery -->

```ts
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

const buyer = {
    name: 'Beispiel Handels GmbH',
    address: {
        line1: 'Beispielgasse 5',
        postalCode: '1010',
        city: 'Wien',
        countryCode: 'AT',
    },
    vatId: 'ATU12345678',
}

export function euDelivery(order: Omit<InvoiceInput, 'buyer' | 'tax'>) {
    return createInvoice({
        ...order,
        buyer,
        // The VAT identifier of the seller is part of the order.
        deliveryDate: '2026-11-30',
        delivery: { address: buyer.address },
        tax: 'intra-community-supply',
    })
}
```

- All names but `'zero-rated'` and `'exempt'` have one exemption reason code each, which the XML contains without further input. `<InvoiceNotes>` shows the reason in the language of the page, for `'intra-community-supply'` "Steuerfreie innergemeinschaftliche Lieferung" or "VAT-exempt intra-community supply". Your own `exemptionReason` appears below it and in the XML.
- The outputs report what is missing together with all other mistakes, each with the path of the input, for example `delivery.address` with the rule `BR-IC-12`.
- The categories for the Canary Islands, Ceuta and Melilla (`L` and `M`) are not supported.
- The table describes the data, not which category applies to a sale. Have a tax adviser decide that.

## QR code for the transfer

`<InvoicePaymentCode>` shows a QR code that banking apps in the SEPA area read. It fills in the account, the amount and the reference:

<!-- snippet: web/src/tests/docs/recipes/zugferd-payment-code.tsx#payment-code -->

```tsx
import {
    InvoicePaymentCode,
    InvoicePaymentTerms,
    Text,
    View,
} from '@rentnerkev/pdf'

/** The end of an invoice: how to pay it, with a code for the banking app. */
export function Payment() {
    return (
        <View className="mt-4 flex items-center gap-4 break-inside-avoid">
            <InvoicePaymentCode className="w-[32mm]" />
            <View className="flex-1">
                <Text className="font-bold">Bezahlen per Banking-App</Text>
                <InvoicePaymentTerms />
            </View>
        </View>
    )
}
```

- The code follows version 002 of the [guideline of the European Payments Council](https://en.wikipedia.org/wiki/EPC_QR_code) (EPC069-12), known as "GiroCode" in Germany.
- The recipient is `payment.accountName`, or the name of the seller without one. The amount is `totals.payableAmount`, so a prepaid amount is already taken off.
- The reference is `payment.reference`, or the number of the invoice without one. A creditor reference such as `RF18 5390 0754 7034` is written as a structured reference.
- The code holds up to 70 characters of the name and 140 of the reference. Longer ones are shortened.
- Without a transfer, the component draws nothing, so it can be part of every template. That is the case for a credit note, a direct debit, a currency other than the euro, an amount of zero, and an invoice without `payment.iban`.
- An account outside of the European Economic Area, for example in Switzerland, needs `payment.bic` as well. Without it, there is no code.
- Keep the code at 25 mm or wider. All rules for the size and color of a [QR code](../usage.md#qr-codes) apply.

## SEPA direct debit

With the `meansCode` `'59'`, the seller collects the amount instead of waiting for a transfer:

<!-- snippet: web/src/tests/docs/recipes/zugferd-direct-debit.ts#direct-debit -->

```ts
import { createInvoice, type InvoiceInput } from '@rentnerkev/pdf'

/** The invoice of a customer who has given a SEPA mandate. */
export function collectedInvoice(order: Omit<InvoiceInput, 'payment'>) {
    return createInvoice({
        ...order,
        // The day on which the amount is collected.
        dueDate: '2026-12-15',
        paymentTerms: undefined,
        payment: {
            meansCode: '59',
            mandateReference: 'M-1042',
            creditorId: 'DE98 ZZZ 09999999999',
            debitedIban: 'DE02 1203 0000 0000 2020 51',
        },
    })
}
```

`<InvoicePaymentTerms>` then shows:

```text
Der Zahlbetrag wird am 15.12.2026 per SEPA-Lastschrift eingezogen.
Mandatsreferenz: M-1042
Gläubiger-ID: DE98ZZZ09999999999
Belastetes Konto: DE02 … 2051
```

- The page shows only the first and last characters of the buyer's account, because an invoice passes through many hands. `<InvoicePaymentTerms fullDebitedIban />` shows all of them. The XML always contains the full account.
- `debitedIban` is optional in the profile `EN 16931` and required in XRechnung.
- `createInvoice()` checks the length and the check digits of the creditor identifier and the account. The length of the creditor identifier is fixed for most countries, by the [overview of the European Payments Council](https://www.europeanpaymentscouncil.eu/document-library/guidance-documents/creditor-identifier-overview).
- A direct debit has no `iban`, `bic` or `accountName` of the seller, and a transfer has no mandate. TypeScript and `createInvoice()` report a field that does not belong to the `meansCode`.

## Order, delivery and item details

Many buyers, public authorities among them, only accept an invoice that names their order. These fields are optional. The brackets contain their business terms in EN 16931:

| Field of the invoice      | What it is                                                                                                     | Shown by                          |
| ------------------------- | -------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| `buyerReference`          | The reference that the buyer asks for, in Germany the Leitweg-ID of an authority (BT-10)                       | `<InvoiceParty party="buyer">`    |
| `purchaseOrderReference`  | The number of the order from the buyer (BT-13)                                                                 | `<InvoiceReferences>`             |
| `salesOrderReference`     | The number of the order at the seller (BT-14)                                                                  | `<InvoiceReferences>`             |
| `contractReference`       | The number of the contract (BT-12)                                                                             | `<InvoiceReferences>`             |
| `projectReference`        | The number of the project (BT-11)                                                                              | `<InvoiceReferences>`             |
| `despatchAdviceReference` | The number of the despatch advice, such as a delivery note (BT-16)                                             | `<InvoiceReferences>`             |
| `invoicingPeriod`         | The time that the invoice covers, such as `{ start: '2026-11-01', end: '2026-11-30' }` (BG-14)                 | `<InvoiceReferences>`             |
| `deliveryDate`            | The day of the delivery or service (BT-72)                                                                     | `<InvoiceDate>`                   |
| `delivery`                | The `address` of the delivery if it is not that of the buyer, and a `partyName` if it has another name (BG-15) | `<InvoiceParty party="delivery">` |

| Field of a line | What it is                                                                                  |
| --------------- | ------------------------------------------------------------------------------------------- |
| `description`   | More about the item than its name (BT-154)                                                  |
| `sellerItemId`  | The article number of the seller (BT-155)                                                   |
| `buyerItemId`   | The article number of the buyer (BT-156)                                                    |
| `standardId`    | A registered number, such as `{ id: '04012345123456', scheme: '0160' }` for a GTIN (BT-157) |
| `period`        | The time that the line covers, if it is not that of the invoice (BG-26)                     |

- `<InvoiceLines>` shows the details of a line below its name.
- `<InvoiceReferences>` and `<InvoiceParty party="delivery">` render nothing on an invoice without these fields, so they can always be part of a template.
- A period has a start, an end or both. It cannot end before it starts.
- UBL requires the number of the purchase order as soon as an invoice has a `salesOrderReference`. Without one, the XML contains `NA` in its place, as [Peppol](https://docs.peppol.eu/poacc/billing/3.0/syntax/ubl-invoice/cac-OrderReference/) asks for. CII has no such rule.
- `readXmlInvoice()` uses the same names for what it reads, except in the `item` of a line: `sellerId` and `buyerId` there are `sellerItemId` and `buyerItemId` here.

## Credit notes and corrected invoices

An invoice that the buyer already has is not changed. A second document corrects it. `createCreditNote()` and `createCorrection()` create it from the invoice:

<!-- snippet: web/src/tests/docs/recipes/zugferd-correction.ts#correction -->

```ts
import { createCorrection, createCreditNote } from '@rentnerkev/pdf'

// Cancels the invoice: the buyer gets all of it back.
const credit = createCreditNote(invoice, {
    number: 'GS-2026-0007',
    issueDate: '2026-12-10',
})

// Gives back one of the three hours.
const partialCredit = createCreditNote(invoice, {
    number: 'GS-2026-0008',
    issueDate: '2026-12-10',
    lines: [
        {
            name: 'Einrichtung Firewall',
            quantity: 1,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
})

// Replaces the invoice: all of it again, with two hours.
const corrected = createCorrection(invoice, {
    number: 'RE-2026-0051',
    issueDate: '2026-12-10',
    lines: [
        {
            name: 'Einrichtung Firewall',
            quantity: 2,
            unit: 'hour',
            unitPrice: 85,
        },
    ],
})
```

Both name the invoice in `precedingInvoices` and take its seller, buyer, delivery and references. Every field of `createInvoice()` can be changed, and a field with the value `undefined` is left out of the new document: `lines: undefined` is a mistake, not the lines of the invoice. The invoice itself does not change. It can also be the saved input or the saved JSON of an invoice, for example from a database.

|                                                | `createCreditNote()`                                                                 | `createCorrection()`      |
| ---------------------------------------------- | ------------------------------------------------------------------------------------ | ------------------------- |
| `lines`                                        | All, or only the ones that you pass                                                  | All, or the ones you pass |
| `charges` and `allowances` of the invoice      | All, or none if you pass `lines`                                                     | All                       |
| `prepaidAmount`, `payment`, `dueDate`, `notes` | None, because the buyer has nothing to pay                                           | As on the invoice         |
| `paymentTerms`                                 | "Dieser Betrag wird Ihnen gutgeschrieben." or "This amount will be credited to you." | As on the invoice         |

- The text of a credit note is German for a buyer in Germany, Austria or Liechtenstein and English for all others. It fits a transfer as well as an amount that the buyer deducts from another invoice. Set `paymentTerms` for a text of your own, and `payment` with the IBAN of the buyer if the invoice should say where the money goes.
- XRechnung asks for payment instructions on a credit note as well. Without a `payment`, the XML contains the code 1, "instrument not defined".
- If the `reference` of the payment is the number of the invoice, a correction has its new number there.
- A new `tax` of a correction counts for all lines, charges and allowances that had the `tax` of the invoice.
- Neither function takes a credit note.

The `type` says which document it is. `createInvoice()` takes it together with `precedingInvoices` as well, for example if the first invoice comes from another program:

| `type`                | Code | What it contains                                                                           | Title of `<InvoiceTitle>` in German |
| --------------------- | ---- | ------------------------------------------------------------------------------------------ | ----------------------------------- |
| `'credit-note'`       | 381  | What the buyer gets back: all lines to cancel an invoice, or only some of them             | Gutschrift                          |
| `'corrected-invoice'` | 384  | The whole invoice again with its right values. It takes the place of the one that was sent | Rechnungskorrektur                  |

- Both use positive quantities and amounts. A corrected invoice does not contain the difference to the first one.
- A corrected invoice needs `precedingInvoices` in every format. Without it, `createInvoice()` fails with `BR-DE-26`, because nobody would know what is corrected. In XML that `validateXmlInvoice()` checks, the same rule is a warning, as in XRechnung itself. On a credit note and an invoice it is optional. An invoice can use it for the invoice of a down payment, for example.
- The `issueDate` of a preceding invoice is optional, but it helps the buyer to find it.
- `<InvoiceReferences>` shows "Vorausgegangene Rechnung: RE-2026-0042 vom 01.12.2026".
- CII, and with it a PDF with an invoice, has room for one preceding invoice. The format `xrechnung-ubl` can name several.
- This describes the documents, not when tax law asks for which one. Have a tax adviser check how you correct invoices, in Germany for example by § 31 (5) UStDV and because "Gutschrift" also means an invoice that the buyer writes (§ 14 (2) UStG).

## What the components show

The components write their labels in German for a German `lang` of the document and in English for any other. Numbers, dates and the names of countries follow the language itself.

- `<InvoiceLines>` names the unit of a quantity in the singular or plural: "1 Einheit" and "3 Stunden" in the invoice of the recipe, "1 unit" and "3 hours" in English. It knows the common units, the same as the [viewer](../usage.md#invoice-data); any other code stays as it is, such as "3 XBX". The XML keeps the code.
- `<InvoiceLines>` lists the charges and allowances of a line below its name, and an allowance has a minus sign.
- `<InvoiceTitle>` shows the type and the number of the invoice as a heading, such as "Rechnung RE-2026-0042". Use a `<Text role="h1">` instead for another title.
- `<InvoiceTotals>` names what a charge is for. Several charges share one row with their sum. The prepaid amount has a row of its own.
- `<InvoiceTotals>` leaves out a total that only repeats the row before it: the total excluding VAT without charges and allowances, the total VAT with one VAT rate, and the total including VAT while it is the amount due. The invoice of the recipe has three rows: "Positionssumme", "USt. 19 %" and "Zahlbetrag". `<InvoiceTotals allRows />` shows every total.
- `<InvoiceParty>` ends the address with the name of the country, such as "Österreich", only if the seller, the buyer and the delivery are not all in one country. `heading={false}` leaves out its first line, "Verkäufer", "Käufer" or "Lieferung an", for example in an address field.
- `<InvoicePaymentTerms>` shows the IBAN in groups of four characters, and for a [direct debit](#sepa-direct-debit) when the amount will be collected.
- `<InvoicePaymentCode>` shows a [QR code for the transfer](#qr-code-for-the-transfer), or nothing if there is none.
- The cells of both tables have the class `px-1`, which keeps the columns apart. `cellClassName` replaces it, for example with `cellClassName="border-b border-gray-200 px-2 py-1"`.

## Output options

`<InvoiceDocument>` and `eInvoice={invoice}` on the JSX or React `Document` write the profile EN 16931. They set PDF/A-3b by default and preserve an explicit `standard="pdf-a-3u"`. The PDF embeds `factur-x.xml` with the `Alternative` relationship and has the Factur-X XMP metadata. PDF/A needs a creation date: it is midnight UTC of the `issueDate` unless `creationDate` sets another. The clock is never read, so the same invoice always gives the same bytes.

For a PDF/A-3 file containing `xrechnung.xml` in CII syntax, choose the profile XRECHNUNG: `<InvoiceDocument invoice={invoice} profile="XRECHNUNG" />` or `eInvoice={{ invoice, profile: 'XRECHNUNG' }}`. To generate standalone XML, call `invoiceToXml(invoice, { format })` with `'factur-x'`, `'xrechnung-cii'` or `'xrechnung-ubl'`. XRechnung needs a buyer reference, seller contact, electronic addresses for both parties and payment instructions.

For XML from another system, use `attachments` and `facturX` on their own with PDF/A-3. [Sample external Factur-X XML](../../fixtures/zugferd/factur-x.xml)

The PDF viewer shows the data of such an invoice beside its pages, compares the two and validates the XML: [E-invoices in the viewer](invoice-viewer.md).

## Amounts and validation

- Quantities, unit prices, VAT rates, percentages and amounts are non-negative numbers or decimal strings. A number counts with its shortest decimal form, so `85.1` is exactly 85.1, and the amounts are calculated from these decimals without rounding errors. A number with more than 15 significant digits fails, because it is usually the result of a calculation with rounding errors, such as `0.1 + 0.2`: round it, or pass a decimal string. Use positive quantities and write [credits](#credit-notes-and-corrected-invoices) with `type: 'credit-note'`. Line net amounts and VAT breakdown amounts round half up to two decimals. The invoice totals sum those rounded values, and the charges and allowances of the invoice count before VAT.
- A `tax` is a rate above 0 or one of the [VAT categories](#vat-categories). Every category but `S` has a rate of 0.
- `validateInvoice(invoice, { profile })` returns the violations of a basic set of rules on an `Invoice` object, each with the path of the input, such as `seller.vatId`, and a message. It runs synchronously in every runtime and loads nothing, so a form can show the issues while someone types. It keeps this set on purpose: the full rules check XML, name business terms and positions in the XML instead of input paths, and differ between CII and UBL.
- `invoiceToXml()` and `eInvoice` on `Document` check the basic set first and then the XML they write with the full rules of `validateXmlInvoice()`: the schema structure, the syntax binding, EN 16931 with its code lists and, for XRechnung, the rules of XRechnung 3.0.2. Every sample invoice of the `Standards` workflow passes them. A broken rule throws or rejects with `INVOICE_INVALID`. `details.rule` names the first broken rule and `details.validation` the check that found it: `'basic'` with [every broken rule and its input](#mistakes-in-an-invoice) in `error.issues`, or `'full'` with the broken rules and their places in the XML there. `details.findings` then has every finding of the XML, a JSON array of `XmlInvoiceFinding` objects (rule, severity, business terms, message, line, column and path). Warnings do not fail an output.
- `validateXmlInvoice(xml)` checks XML itself, from RentnerPDF or any other producer. The reference validators remain the authority for generated documents.

### Mistakes in an invoice

`createInvoice()` checks the whole input, and the outputs check all basic rules, before they fail. One `INVOICE_INVALID` error then names every mistake with its path, what is expected and, for a value or name close to a known one, a suggestion:

```text
Unknown field, which createInvoice() would leave out (at cashDiscount)
3 more mistakes:
- Expected a calendar date in YYYY-MM-DD format, such as "2026-12-01", but got "1.12.2026" (at issueDate)
- Expected an ISO 4217 currency code, such as "EUR", but got "Euro". Did you mean "EUR"? (at currency)
- The check digits do not fit this IBAN, so it has a typing error (at payment.iban)
```

`error.issues` lists all of them with `rule`, `path` and `message`. A form gets them without a `try`: with `onError`, `createInvoice()`, `createCreditNote()` and `createCorrection()` return `undefined` for a wrong input.

<!-- snippet: web/src/tests/docs/recipes/zugferd-form.tsx#form -->

```tsx
import { createInvoice, type InvoiceIssue } from '@rentnerkev/pdf'
import { useState } from 'react'

export function InvoiceForm({ order, onCreate }: InvoiceFormProps) {
    const [draft, setDraft] = useState({ number: '', issueDate: '' })
    const [issues, setIssues] = useState<readonly InvoiceIssue[]>([])

    function errorAt(path: string) {
        return issues.find((issue) => issue.path === path)?.message
    }

    // Mistakes in `order`, which has no fields here.
    const others = issues.filter(({ path }) => !Object.hasOwn(draft, path))

    function create() {
        setIssues([])
        const invoice = createInvoice(
            { ...order, ...draft },
            { onError: (error) => setIssues(error.issues) },
        )
        if (invoice) onCreate(invoice)
    }

    // `Field` is the text field of your application.
    return (
        <form action={create}>
            <Field
                label="Number"
                value={draft.number}
                error={errorAt('number')}
                onChange={(number) => setDraft({ ...draft, number })}
            />
            <Field
                label="Date"
                value={draft.issueDate}
                error={errorAt('issueDate')}
                onChange={(issueDate) => setDraft({ ...draft, issueDate })}
            />
            {others.map(({ path, message }) => (
                <p key={`${path} ${message}`} role="alert">
                    {path}: {message}
                </p>
            ))}
            <button>Create invoice</button>
        </form>
    )
}
```

- `path` and `details.rule` of the error are those of the first mistake. The rule is `INVOICE_INPUT` for a value that `createInvoice()` cannot use. `details.issues` has the same list as JSON.
- An invoice can be right and still lack something that XRechnung asks for, such as the buyer reference. `validateInvoice(invoice, { profile: 'XRECHNUNG' })` returns these issues for the same form, before `invoiceToXml()` fails with them.
- An unknown field is a mistake in every object of the input, because the invoice would lack its value. TypeScript does not see it in data of a database or in a spread object. Take out what belongs to your application first, for example with `const { createdAt, ...buyer } = customer`. A field with the value `undefined` does not count.
- A finished invoice can be the input of another one, such as [its credit note](#credit-notes-and-corrected-invoices). The amounts in its `totals`, its `taxBreakdown`, the `netAmount` of its lines and the amounts of percentages are calculated again.
- An IBAN and a creditor identifier need the length of their country and matching check digits, which the rules of EN 16931 do not check. White space in them is allowed.
- A `unit` has to be one of the [names](#units), a `unitCode` on the list of EN 16931.

### The full validation

The full validation runs in the Rust engine, like `validateXmlInvoice()`, and is loaded on first use:

| Runtime                           | `render()`, `renderToIr()`, `renderToPdf()` and the other asynchronous outputs                  | `invoiceToXml()`, `renderSync()` and `renderToIrSync()`                       |
| --------------------------------- | ----------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Node.js and Bun                   | Native addon, else `rentnerpdf_invoice.wasm` from the package                                   | The same, loaded at once                                                      |
| Cloudflare Workers                | The module the Worker bundles                                                                   | The same, instantiated at once                                                |
| Browsers (also the worker engine) | `rentnerpdf_invoice.wasm` of the build, or under the `assetBaseUrl` of the last engine with one | Only once `await loadInvoiceValidation()` has resolved; before, the basic set |

- In a browser, call `loadInvoiceValidation()` once before synchronous outputs. The [Vite plugin](../usage.md#browser-assets) and Next.js serve the module; with [copied files](../usage.md#copy-the-engine-files), pass their `assetBaseUrl`. It rejects if the module cannot load. Asynchronous outputs load the module by themselves, from under the `assetBaseUrl` of the last engine that was created with one, if any; `createWorkerEngine()` validates on the page, where it evaluates the document.
- An asynchronous output that cannot load the module, for example on a page whose Content Security Policy forbids WebAssembly or that does not serve the file, keeps the basic set and does not try again until `loadInvoiceValidation()` succeeds. Call `loadInvoiceValidation()` where an invoice must not leave without the full check: its rejection tells you.
- The extra work per invoice is one read of its XML by the engine. The native engine does it off the event loop on its own threads, without waiting for the queued renders, for every asynchronous output of an engine, such as `render()`, `renderMany()` and `renderToPdf()`. Synchronous outputs, `renderToIr()`, which has no engine, and the WebAssembly engine validate on the calling thread.
- An invoice is validated once per syntax: later outputs of the same invoice, and those that run at the same time, share the result.

```sh
bun scripts/validate-pdf.ts --install
bun scripts/validate-pdf.ts --flavour 3b --zugferd
bun scripts/validate-pdf.ts --e-invoices
```

These repository commands install the pinned validators and check the recipe and representative invoices with veraPDF, Mustang and KoSIT. Java 25 is the CI runtime.

## Stationery

Use the native engine to render PDF/A on imported stationery. Its fonts must be embedded. The native engine redraws the stationery, including its text as vector outlines. Invoices without stationery work with both the native and WebAssembly engines.

## Uploaded invoices

`openInvoice()` opens an invoice that you received: a Factur-X or ZUGFeRD PDF, or an XML file such as an XRechnung. Pass it the `File` of an upload or its bytes. This function takes the form of a request, `await request.formData()`:

<!-- snippet: web/src/tests/docs/recipes/zugferd-upload.ts#upload -->

```ts
import { openInvoice } from '@rentnerkev/pdf'

/** What the page shows about an uploaded PDF or XML file. */
export async function readUpload(form: FormData) {
    const file = form.get('invoice')
    if (!(file instanceof File)) return { message: 'Choose a file' }
    const received = await openInvoice(file)
    if (!received.invoice) return { message: received.message }

    const { number, seller, totals, currency } = received.invoice
    const { valid, errors, message } = await received.validate()
    return {
        number, // 'RE-2026-0042'
        seller: seller.name, // 'Muster IT GmbH'
        amount: totals.payableAmount, // '838.95'
        currency, // 'EUR'
        valid,
        errors: errors.map((error) => `${error.rule}: ${error.message}`),
        message, // why the rules do not apply, for example to MINIMUM
    }
}
```

A file without an invoice, a damaged one or a PDF with a password throws nothing: the result has a `message`, and a `code` to write your own. [Received invoices](../usage.md#received-invoices) lists the codes and everything else that an opened invoice has.

Treat the values like those of any other upload. An invoice opens even if it breaks rules, so validate it before you use its amounts. Each error names its `rule`, such as `BR-CO-10`, the business terms and the line, column and path in the XML, as [Validate invoice XML](../usage.md#validate-invoice-xml) describes. The [support table](../usage.md#e-invoice-support) lists what is checked for each profile. It is a technical check, not a legal or tax assessment of the invoice.

`toReport()` returns the JSON [validation report](../usage.md#validation-report) that the viewer's **Download report** saves: the file with its SHA-256 hash, the versions of RentnerPDF and of the rules, and each finding. This server example stores the report beside the upload:

<!-- snippet: web/src/tests/docs/recipes/zugferd-report.ts#report -->

```ts
import { writeFile } from 'node:fs/promises'
import { openInvoice, type XmlInvoiceReport } from '@rentnerkev/pdf'

/** Validates an uploaded PDF or XML invoice and stores the report as JSON. */
export async function storeInvoiceReport(
    upload: File,
    path: string,
): Promise<XmlInvoiceReport | undefined> {
    const received = await openInvoice(upload)
    if (!received.invoice) return undefined
    const report = await received.toReport()
    await writeFile(path, `${JSON.stringify(report, null, 2)}\n`)
    return report
}
```

The reader stops at 32 MiB of XML by default (`limits` of `openInvoice()`). The [limits](../usage.md#resource-limits) `maxAssetBytes` and `maxLetterheadParseBytes` of the engine apply to the size of a PDF and the work of reading its files. Limit the size of uploads in your proxy or host as well.

### Single steps

The functions behind `openInvoice()` are [stable APIs](../usage.md#stable-functions-for-received-invoices) of their own, for example for a validation that needs no data:

<!-- snippet: web/src/tests/docs/recipes/zugferd-steps.ts#steps -->

```ts
import { getInvoiceFile, validateXmlInvoice } from '@rentnerkev/pdf'

/** The validation of the XML in a PDF, or undefined for any other PDF. */
export async function validatePdfInvoice(pdf: Uint8Array) {
    const file = await getInvoiceFile(pdf)
    return file && (await validateXmlInvoice(file.xml))
}
```

`getInvoiceFile()` returns the name and the bytes of the XML in a PDF, or `undefined` for any other PDF. It finds the file [by its name](../usage.md#e-invoice-support), as the viewer does, and needs no fonts, so it also works in a [Cloudflare Worker](cloudflare-workers.md) without them. `engine.getInvoiceFile()` and the worker engine of `createWorkerEngine()` have the method too, with a `signal` option. Unlike `openInvoice()`, it rejects with `UNSUPPORTED_PDF` for a damaged or encrypted file. The result comes from the PDF as it is:

- **The name** can be anything that ends in `.xml`, also with slashes. Do not use it as a path.
- **The XML** is not checked. If its data is damaged, it is empty or differs from the original.

## Invoices as XML

An invoice that arrives as XML only, such as an XRechnung, has no pages to read or print. `toPdf()` of an opened invoice renders its content as a PDF. It lays out the data of CII or UBL 2.1 with the invoice components, in English or, with `locale: 'de'`, in German.

<!-- snippet: web/src/tests/docs/recipes/zugferd-xml-view.ts#view -->

```ts
import { readFile, writeFile } from 'node:fs/promises'
import { openInvoice } from '@rentnerkev/pdf'

const received = await openInvoice(await readFile('xrechnung.xml'), {
    fileName: 'xrechnung.xml',
})
if (!received.invoice) throw new Error(received.message)

// The PDF is for reading and printing; xrechnung.xml stays the invoice.
export const pdf = await received.toPdf({ locale: 'de' })
await writeFile('xrechnung.pdf', pdf)
```

- The PDF is a view of the XML, not the invoice. The XML file stays the original invoice and has to be archived as it was received; the PDF does not replace it.
- The first page says so and names the original file with the SHA-256 hash of its bytes, so a printout can be matched to the file. A string is hashed as UTF-8. The footer of each page names the file again.
- The PDF embeds no XML and has no Factur-X, ZUGFeRD or XRechnung metadata: `getInvoiceFile()` returns `undefined` for it. It is not PDF/A.
- It shows the data that the viewer's [invoice tab](../usage.md#invoice-data) shows. What the invoice components do not cover, such as references, delivery, the payee, the tax representative and the details of line items, appears in sections of labeled values. Codes keep their value beside the name, for example "Credit note (381)", "3 hours (HUR)" or "Germany (DE)". Unlike [the components](#what-the-components-show) on their own, it always shows every total and every country. Amounts, rates and dates are formatted in the language of the PDF; the original values stay in the XML.
- It does not validate the invoice. `validate()` checks the XML, as [uploaded invoices](#uploaded-invoices) describe.
- `renderXmlInvoice(xml, { fileName, locale })` renders the same PDF from the XML without opening it first.
- `renderXmlInvoice()` rejects with `INVOICE_INVALID` for XML that the reader refuses. `details.status` is `'unsupported'` for other XML, such as ZUGFeRD 1.0 or Order-X, or `'unreadable'` with the `reason`, `message`, `line`, `column` and `encoding` of the reading. `options.limits` sets the reader's limits.
- Node.js and Bun read and render with the native addon and the default engine of `render()`; `engine` renders with another one, such as one with your own fonts. A Cloudflare Worker bundles the reader but not the fonts: give them to [`configurePdf()`](cloudflare-workers.md) or pass an `engine` that has some, otherwise the call rejects with a `TypeError`. In a browser, `toPdf()` renders in the worker of the page, as [`usePdf()`](../usage.md#live-preview) does. For `renderXmlInvoice()` there, pass `assetBaseUrl` for the reader and an `engine` from `createWorkerEngine()` or `createEngine({ backend: 'wasm', assetBaseUrl })`, as the [browser assets](../usage.md#browser-assets) describe. `renderXmlInvoice()` holds the code of the default engine, so the [Vite plugin](tanstack-start.md#configuration) accepts it in a client bundle only with `rentnerPdf({ client: 'allow' })`, like `render()`; otherwise render the view on the server. `PdfViewer` offers the same PDF, in English or for a [German viewer](../usage.md#language-of-the-viewer) in German, for an [invoice XML source](../usage.md#invoice-xml-files) with **Download PDF**, without `client: 'allow'`: its worker writes the PDF.
