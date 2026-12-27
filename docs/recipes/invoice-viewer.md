# E-invoices in the viewer

`PdfViewer` opens electronic invoices in the browser: a Factur-X or ZUGFeRD PDF with the **Invoice** tab beside its pages, and invoice XML, such as an XRechnung, in place of the pages. It reads, compares and validates the invoice on the device and sends nothing to a server.

The [Next.js](../../examples/nextjs/README.md) and [TanStack Start](../../examples/tanstack-start/README.md) examples open a Factur-X PDF at `/e-invoice` and an XRechnung at `/xrechnung`. CI builds them with the package it has just built and tests both pages in Chromium and Firefox.

## The viewer

`src/features/invoice-viewer/index.tsx` of the TanStack Start example:

<!-- snippet: examples/tanstack-start/src/features/invoice-viewer/index.tsx -->

```tsx
import { PdfViewer, viewerGerman } from '@rentnerkev/pdf/viewer'

// A Factur-X or ZUGFeRD PDF opens with its Invoice tab beside the pages; an
// invoice XML file, such as an XRechnung, shows the invoice in their place.
// The texts and formats are English, or German with `viewerGerman`.
export function InvoiceViewer({
    source,
    locale = 'en',
}: {
    source: string
    locale?: 'en' | 'de'
}) {
    return (
        <PdfViewer
            source={source}
            language={locale === 'de' ? viewerGerman : undefined}
            toolbar={{ invoice: true }}
            sidebar="invoice"
            className="h-full w-full"
        />
    )
}
```

- `toolbar={{ invoice: true }}` adds the **Invoice** tab, and `sidebar="invoice"` opens it with the PDF. A PDF without an invoice shows its pages, and the tab says it found none.
- An XML source needs neither: the viewer tells XML from a PDF by the first KiB of the file and shows the invoice in place of the pages, as [invoice XML files](../usage.md#invoice-xml-files) describe.
- `language={viewerGerman}` shows the viewer and the invoice in German, with amounts such as `1.234,56 €`, and **Download PDF** writes a German PDF. The [language of the viewer](../usage.md#language-of-the-viewer) is English without it, and so are the names of its parts below. The examples open `/xrechnung` in German.
- Load the component like any `PdfViewer`: Next.js with `next/dynamic` and `ssr: false` ([Next.js recipe](nextjs.md#an-existing-pdf)), TanStack Start as it is ([TanStack Start recipe](tanstack-start.md#an-existing-pdf)).

## What the viewer shows

| Part                          | What it does                                                                                                                                               | Details                                                  |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| **Comparison with the pages** | Looks for the main values of the XML, such as the invoice number, the IBAN and the totals, in the text of the pages, highlights them and goes to them      | [Invoice data](../usage.md#invoice-data)                 |
| **Validation**                | Checks the XML against EN 16931 and, for XRechnung, XRechnung 3.0.2, and lists every finding with its rule, business terms and position, always in English | [Validate invoice XML](../usage.md#validate-invoice-xml) |
| Invoice data                  | Every section of the invoice, formatted in the language of the viewer; **Show original values** shows them as the XML has them                             | [Invoice data](../usage.md#invoice-data)                 |
| **Download XML**              | Saves the XML byte for byte                                                                                                                                | [Invoice data](../usage.md#invoice-data)                 |
| **Download** with a file name | Saves a file that the XML embeds in a supporting document, such as a time sheet, under a cleaned name and without opening it                               | [Invoice data](../usage.md#invoice-data)                 |
| **Download report**           | Saves the result of the validation as JSON, with the SHA-256 hash of the XML                                                                               | [Validation report](../usage.md#validation-report)       |
| **Download PDF**              | For an XML source only: saves a PDF of the invoice to read and print, which names the XML as the original invoice                                          | [Invoice XML files](../usage.md#invoice-xml-files)       |

The comparison needs pages, so an XML source shows the validation first. The [support table](../usage.md#e-invoice-support) lists the profiles and versions that the viewer reads and validates, and what the validation and the comparison do not cover.

## Assets and Content Security Policy

- The tab loads its parts on first use: the WebAssembly module of the reader, `rentnerpdf_invoice.wasm`, the comparison and the validation. The bundler emits them with the viewer, as Vite and Next.js do for the examples. With `assetBaseUrl`, the viewer loads the module from there: copy the package's `dist/wasm/pkg/` as [Copy the engine files](../usage.md#copy-the-engine-files) describes.
- An XML source loads only the reader, not the PDF engine. **Download PDF** loads the PDF engine in the viewer's worker on its first click, so the [Vite plugin](tanstack-start.md#configuration) needs no `client: 'allow'` for it.
- A page whose Content Security Policy has no `'wasm-unsafe-eval'` in `script-src` works too if the viewer's worker script comes without that policy: the worker, which compiles the PDF engine for such a page, reads and validates the XML. CI tests both kinds of sources on a page with `script-src 'self'` in Chromium and Firefox.

## On the server

The same reader and validation run in Node.js, Bun and Cloudflare Workers. The [ZUGFeRD recipe](zugferd.md#uploaded-invoices) validates an uploaded PDF or XML invoice and stores the report, and [renders invoice XML as a PDF](zugferd.md#invoices-as-xml).
