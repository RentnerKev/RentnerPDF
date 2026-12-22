# RentnerPDF with Next.js

An existing PDF and two e-invoices in the viewer, and an invoice editor whose pages follow every keystroke. One document definition serves the preview and the PDF.

| Page            | What it shows                                                                     | Start reading at                                                                                                             |
| --------------- | --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `/viewer`       | `PdfViewer` opens `public/sample.pdf`                                             | [`app/viewer/page.tsx`](src/app/viewer/page.tsx)                                                                             |
| `/editor`       | `PdfPreview` with pages from the server, no WebAssembly in the browser            | [`render-on-server.ts`](src/pdf/render-on-server.ts), [`api/invoice-preview/route.ts`](src/app/api/invoice-preview/route.ts) |
| `/editor/local` | The same editor with the WebAssembly engine in a Web Worker                       | [`render-in-browser.ts`](src/pdf/render-in-browser.ts)                                                                       |
| `/e-invoice`    | `PdfViewer` opens `public/invoice.pdf`, a Factur-X invoice, with its invoice data | [`features/invoice-viewer`](src/features/invoice-viewer/index.tsx)                                                           |
| `/xrechnung`    | The same viewer in German with `public/xrechnung.xml`, an XRechnung without a PDF | [`app/xrechnung/page.tsx`](src/app/xrechnung/page.tsx)                                                                       |

The editor's invoice is in [`invoice-document.ts`](src/pdf/invoice-document.ts). **Download** in the toolbar of the preview exports it.

`/e-invoice` and `/xrechnung` open one invoice that RentnerPDF wrote twice: as a Factur-X PDF and as an XRechnung. The [e-invoice recipe](../../docs/recipes/invoice-viewer.md) explains what the viewer shows.

## Run it

Needs Node.js 22.14 or later and `@rentnerkev/pdf` 1.3.2 or later.

```sh
npx create-next-app@latest pdf-example --example https://github.com/RentnerKev/RentnerPDF/tree/main/examples/nextjs
cd pdf-example
npm install @rentnerkev/pdf
npm run dev
```

Open <http://localhost:3000>. `package.json` leaves `@rentnerkev/pdf` out, because CI tests the example with the package it has just built.

## Before you go live

- **Access:** the preview route does the work of a PDF export. Protect it with the same session and permission checks.
- **Limits:** typing sends a request per change, up to three at a time, so a rate limit made for exports is too low. [`invoice-draft.ts`](src/pdf/invoice-draft.ts) limits the draft and `maxPages` the document. Limit the size of the request body in your proxy or host.
- **Personal data:** `/editor` sends every draft to your server, also before the user saves it. Keep request bodies out of logs and error reports. `/editor/local` keeps the draft in the browser.

The [Next.js recipe](../../docs/recipes/nextjs.md#pdf-viewer-and-live-preview) explains the setup, the [usage guide](../../docs/usage.md#browser-preview) all options.
