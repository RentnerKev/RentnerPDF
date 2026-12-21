# RentnerPDF with TanStack Start

An existing PDF and two e-invoices in the viewer, and an invoice editor whose pages follow every keystroke. One document definition serves the preview and the PDF.

| Page            | What it shows                                                                     | Start reading at                                                                                                   |
| --------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `/viewer`       | `PdfViewer` opens `public/sample.pdf`                                             | [`routes/viewer.tsx`](src/routes/viewer.tsx)                                                                       |
| `/editor`       | `PdfPreview` with pages from a server route, no WebAssembly in the browser        | [`render-on-server.ts`](src/pdf/render-on-server.ts), [`server/invoice-preview.ts`](src/server/invoice-preview.ts) |
| `/editor/local` | The same editor with the WebAssembly engine in a Web Worker                       | [`render-in-browser.ts`](src/pdf/render-in-browser.ts), [`rentnerpdf-assets.ts`](rentnerpdf-assets.ts)             |
| `/e-invoice`    | `PdfViewer` opens `public/invoice.pdf`, a Factur-X invoice, with its invoice data | [`features/invoice-viewer`](src/features/invoice-viewer/index.tsx)                                                 |
| `/xrechnung`    | The same viewer with `public/xrechnung.xml`, an XRechnung without a PDF           | [`routes/xrechnung.tsx`](src/routes/xrechnung.tsx)                                                                 |

The editor's invoice is in [`invoice-document.ts`](src/pdf/invoice-document.ts). **Download** in the toolbar of the preview exports it.

`/e-invoice` and `/xrechnung` open one invoice that RentnerPDF wrote twice: as a Factur-X PDF and as an XRechnung. The [e-invoice recipe](../../docs/recipes/invoice-viewer.md) explains what the viewer shows.

[`vite.config.ts`](vite.config.ts) adds two plugins: `rentnerPdf()` keeps the engine on the server and fails a build that puts it into a page, and `rentnerPdfAssets()` serves the files the Web Worker loads at run time, the WebAssembly engine and the default fonts. Vite does not copy them.

## Run it

Needs Node.js 22.14 or later and `@rentnerkev/pdf` 1.3.2 or later.

```sh
npx gitpick RentnerKev/RentnerPDF/tree/main/examples/tanstack-start pdf-example
cd pdf-example
npm install
npm install @rentnerkev/pdf
npm run dev
```

Open <http://localhost:5173>. `npm run build` and `npm start` run the production server on port 3000. `package.json` leaves `@rentnerkev/pdf` out, because CI tests the example with the package it has just built.

## Before you go live

- **Access:** the preview route does the work of a PDF export. Protect it with the same session and permission checks.
- **Limits:** typing sends a request per change, up to three at a time, so a rate limit made for exports is too low. [`invoice-draft.ts`](src/pdf/invoice-draft.ts) limits the draft and `maxPages` the document. Limit the size of the request body in your proxy or host.
- **Personal data:** `/editor` sends every draft to your server, also before the user saves it. Keep request bodies out of logs and error reports. `/editor/local` keeps the draft in the browser.

The [TanStack Start recipe](../../docs/recipes/tanstack-start.md#pdf-viewer-and-live-preview) explains the setup, the [usage guide](../../docs/usage.md#browser-preview) all options.
