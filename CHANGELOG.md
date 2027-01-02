# Changelog

## v1.5.1

### Browser

- **The engine that a page downloads is 38 % smaller.** `<PdfPreview document>`, `usePdf()`, `<PdfDownload>` and `createWorkerEngine()` load about 1.3 MB with Brotli instead of 2 MB, and so does the viewer for the PDF of a document. The PDFs stay the same and the code of an app does not change. The word dictionaries for the line breaks of Thai, Lao, Khmer and Myanmar are files of their own now, which load when a document needs them. Apps that copy the engine files one by one need the new ones, `rentnerpdf_browser.wasm` and `rentnerpdf_dictionary_*.bin`; copies of the whole folder have them ([guide](docs/usage.md#browser-assets)). [#618](https://github.com/RentnerKev/RentnerPDF/pull/618)
- `<PdfViewer document>` broke Thai, Lao, Khmer and Myanmar text at other places than the PDF, or not at all, so its pages could differ from those of the download. It uses the same dictionaries now. [#618](https://github.com/RentnerKev/RentnerPDF/pull/618)

## v1.5.0

[v1.4.0...v1.5.0](https://github.com/RentnerKev/RentnerPDF/compare/v1.4.0...v1.5.0)

### Highlights

- **Write a whole e-invoice with one component.** `<InvoiceDocument invoice={invoice} letterhead={file('letterhead.pdf')} />` is the finished PDF with its Factur-X XML, in German or English. The letterhead needs the native engine on a server; in browsers, use a `logo`. VAT and units are plain words, such as `tax: 19` and `unit: 'hour'`, and a form gets all mistakes at once without a `try`. The checks are technical and do not replace a legal or tax assessment. [#608](https://github.com/RentnerKev/RentnerPDF/pull/608) · [#609](https://github.com/RentnerKev/RentnerPDF/pull/609) · [#610](https://github.com/RentnerKev/RentnerPDF/pull/610)
- **Cover more kinds of invoices.** Discounts, charges, prepaid amounts, order references, delivery addresses, SEPA direct debits, deliveries to other EU countries and exports are in the pages and in the XML. `createCreditNote()` cancels an invoice and `createCorrection()` replaces it. [#560](https://github.com/RentnerKev/RentnerPDF/pull/560) · [#561](https://github.com/RentnerKev/RentnerPDF/pull/561) · [#562](https://github.com/RentnerKev/RentnerPDF/pull/562) · [#563](https://github.com/RentnerKev/RentnerPDF/pull/563) · [#564](https://github.com/RentnerKev/RentnerPDF/pull/564) · [#610](https://github.com/RentnerKev/RentnerPDF/pull/610)
- **Open received invoices with one call.** `openInvoice(file)` reads a PDF or XML into plain values. `validate()` on the result checks the invoice, and `toPdf()` renders it as a PDF. `openInvoice()` and the functions behind it are stable. [#565](https://github.com/RentnerKev/RentnerPDF/pull/565) · [#601](https://github.com/RentnerKev/RentnerPDF/pull/601)
- **Preview React documents without a server.** `<PdfPreview document={<Invoice {...draft} />} toolbar />` renders your React components in the browser and shows every change at once. `<PdfDownload>` and `usePdf()` take them too. `previewResponse()` checks the input of a route with a schema. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603) · [#607](https://github.com/RentnerKev/RentnerPDF/pull/607)
- **Fill in forms.** `<TextField>`, `<CheckboxField>`, `<RadioField>`, `<SelectField>`, `<ListField>` and `<ButtonField>` take part in the layout and draw their labels. [#568](https://github.com/RentnerKev/RentnerPDF/pull/568) · [#596](https://github.com/RentnerKev/RentnerPDF/pull/596)
- **Protect PDFs with a password.** `encryption` encrypts a PDF with AES-256 and names what readers should not allow. `openPdf(file, { password, onError })` opens one without a `try`. [#566](https://github.com/RentnerKev/RentnerPDF/pull/566) · [#600](https://github.com/RentnerKev/RentnerPDF/pull/600)
- **Write more without a workaround.** `<QrCode>`, `<InvoicePaymentCode>` for bank transfers, `<List>` with bullets and numbers, `<Note>` for comments, `background` for images behind boxes, and labels inside a text. [#567](https://github.com/RentnerKev/RentnerPDF/pull/567) · [#569](https://github.com/RentnerKev/RentnerPDF/pull/569) · [#570](https://github.com/RentnerKev/RentnerPDF/pull/570) · [#575](https://github.com/RentnerKev/RentnerPDF/pull/575) · [#576](https://github.com/RentnerKev/RentnerPDF/pull/576) · [#602](https://github.com/RentnerKev/RentnerPDF/pull/602)
- **Set up fonts and files once.** `configurePdf({ fonts: ['fonts/Brand.ttf'], browser: { fonts: ['/fonts/Brand.woff2'] } })` holds for every render on the server and in the browser that gets no `engine` of its own, and `<Image src={file('logo.png')} />` needs no `readFile()`. [#572](https://github.com/RentnerKev/RentnerPDF/pull/572) · [#598](https://github.com/RentnerKev/RentnerPDF/pull/598) · [#599](https://github.com/RentnerKev/RentnerPDF/pull/599)
- **Say how a PDF opens.** `initialView` sets the first page, the zoom, the arrangement and the sidebar for readers and for `<PdfViewer>`. [#574](https://github.com/RentnerKev/RentnerPDF/pull/574)
- **Find mistakes sooner.** Options that do not exist are reported, misspelled ones that should protect a PDF fail, and `debugLayout` draws the boxes of the layout. [#573](https://github.com/RentnerKev/RentnerPDF/pull/573) · [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- **Check `<PdfPreview document>` when you update.** It shows the live preview instead of an `<iframe>`, so `debounceMs` and the attributes of the `<iframe>` are gone. The remaining experimental APIs become stable in v1.6.0 if no incompatible change follows. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603) · [#611](https://github.com/RentnerKev/RentnerPDF/pull/611)

### Stable APIs

- **Rely on the functions for received invoices.** `readXmlInvoice()`, `validateXmlInvoice()`, `createXmlInvoiceReport()` and `renderXmlInvoice()` are no longer experimental, so SemVer applies to them, as it does to `getInvoiceFile()` ([what is promised](docs/usage.md#stable-functions-for-received-invoices)). They take an `ArrayBuffer` too, such as `await file.arrayBuffer()`. In their types, `rules` allows later versions of XRechnung, and the helper type `XmlInvoiceFields` is gone. Writing invoices stays experimental. [#565](https://github.com/RentnerKev/RentnerPDF/pull/565)
- **The last experimental APIs get a date.** `usePdf()`, `<PdfPreview>`, `<PdfDownload>` and what renders for them, the render worker, and the functions, components and types that write e-invoices become stable in v1.6.0 if no incompatible change follows after v1.5.0. New options and properties do not delay that. Before, every addition started the wait again ([guide](docs/usage.md#experimental-apis)). [#611](https://github.com/RentnerKev/RentnerPDF/pull/611)

### Passwords

- `encryption` protects a PDF with a password: its content, attachments, bookmarks and metadata are encrypted with AES-256. `userPassword` opens the PDF, `ownerPassword` opens it with all permissions, and `permissions` names what readers should not allow, such as printing or copying. All functions that render a PDF, `pdfResponse()` with a request, `exportPages()` and `mergePdfs()` take the option on both engines, and so do `render()`, `renderDetailed()`, `exportPages()` and `mergePdfs()` of the worker engine. Previews do not take it. PDF/A and Factur-X forbid encryption, so such a document fails before it renders ([guide](docs/usage.md#password-and-permissions)). The WebAssembly engine grows by 35 kB or 0.6 %. [#566](https://github.com/RentnerKev/RentnerPDF/pull/566)
- The PDF viewer prepares a password with umlauts, accents or unusual spaces as the PDF standard asks for (SASLprep), so it opens the file however the keyboard composes them. If the program that wrote the file skipped this step, the password also works exactly as it was typed there. [#566](https://github.com/RentnerKev/RentnerPDF/pull/566)
- `openPdf(file, { password, onError })` needs no `try` for a wrong password or a broken file: `onError` gets the reason with its `code`, and the result is `undefined` ([guide](docs/usage.md#pdfs-with-a-password)). Without `onError`, it throws as before. [#600](https://github.com/RentnerKev/RentnerPDF/pull/600)
- `onPassword` of `openPdf()` may return `null` to give up, also by its type. Opening ends with `INCORRECT_PASSWORD` after 100 wrong passwords; before, a function that always gave the same one ran forever. [#600](https://github.com/RentnerKev/RentnerPDF/pull/600)

### Setup

- **Set up fonts, the theme and limits once.** `configurePdf({ fonts, theme })` applies to `render()`, `renderToPdf()`, `pdfResponse()` and all other functions that get no `engine`, on Node.js, Bun and Cloudflare Workers, and to `usePdf()`, `<PdfPreview>` and `<PdfDownload>` in the browser. It also takes a function, for example to read a theme from a file, which runs with the first render ([guide](docs/usage.md#one-setup-for-all-renders)). [#572](https://github.com/RentnerKev/RentnerPDF/pull/572)
- **Fonts are paths.** `fonts: ['fonts/Brand.ttf']` needs no `readFile()`: `configurePdf()`, `createEngine()` and `createWorkerEngine()` read paths and URLs themselves, and a missing file is named in the error. `engine.registerFont()` still takes only bytes and `data:` URLs. [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- `browser` in `configurePdf()` has the options of the page, so one file sets up the server and the browser: `configurePdf({ fonts: ['fonts/Brand.ttf'], browser: { fonts: ['/fonts/Brand.woff2'] } })` ([guide](docs/usage.md#own-fonts-in-the-browser)). [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- **Pictures, letterheads and attachments of your project need no `readFile()`:** `<Image src={file('logo.png')} />`. `file()` works for `src` of `<Image>`, `<Svg>` and attachments, for `background` and for `letterhead`, in both JSX paths and the factories, on Node.js and Bun. A string is still never read as a path, so values from users cannot show files of your server ([guide](docs/usage.md#files-of-your-project)). [#599](https://github.com/RentnerKev/RentnerPDF/pull/599)
- `letterhead` takes the file on its own: `<Page letterhead={file('letterhead.pdf')}>` or the bytes of the PDF. `{ src, page }` still chooses another page of it. [#599](https://github.com/RentnerKev/RentnerPDF/pull/599)
- In Cloudflare Workers, `render()` and `pdfResponse()` work without an `engine` as soon as `configurePdf()` has fonts. Before, every call needed an `engine`. [#572](https://github.com/RentnerKev/RentnerPDF/pull/572)

### Browser

- **Preview and download React documents without a server.** `<PdfPreview document={<Invoice {...draft} />} toolbar />`, `<PdfDownload document={<Invoice {...draft} />}>` and `usePdf(<Invoice {...draft} />)` take the components of `@rentnerkev/pdf/react` with hooks, context, `use()` and `Suspense`. React renders them on the page and the engine lays them out in its Web Worker, so the data stays in the browser. Before, such a document had to be written a second time with the factories ([guide](docs/usage.md#live-preview)). [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)
- **`<PdfPreview document>` shows the live preview** that the form with pages from a server has: the pages follow every change at once and keep their place, look the same in every browser, and `toolbar`, `sidebar`, `onElementClick`, `fileName` and the zoom work. Before, it showed the PDF in an `<iframe>`. To keep that, show the `url` of `usePdf()` in an `<iframe>` of your own ([guide](docs/usage.md#pdf-files-in-the-page)). `debounceMs` and the attributes of the `<iframe>` are gone from its properties, and an `engine` of your own needs `renderPreview()`, which all engines of the package have. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)
- **Check the input of a preview with a schema.** `previewResponse(request, (draft) => <Invoice {...draft} />, { schema })` takes a schema of Zod, Valibot, ArkType or another library with [Standard Schema](https://standardschema.dev). The document gets the checked value with its type, and other input is answered with status 400 and the names of the fields ([guide](docs/usage.md#live-preview)). [#607](https://github.com/RentnerKev/RentnerPDF/pull/607)
- The error of `<PdfPreview render="/api/…">` contains what the route says about a request that it refuses. Before, it only had the status. [#607](https://github.com/RentnerKev/RentnerPDF/pull/607)
- `<PdfPreview>` writes a failed render to the console when it has neither `error` nor `onError`. Before, it showed `fallback` forever and said nothing. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)
- A `<Suspense>` boundary with much content, more than about 12 KB of markup, made `renderToPdf()` fail with "the React render is incomplete". It renders in its place now. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)

### Finding mistakes

- Options that do not exist, such as `onProgres`, give an `UNKNOWN_OPTION` warning in every function that renders, creates an engine or writes a PDF. Before, they had no effect and nothing said so. `configurePdf()` refuses them. [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- Options that are meant to protect a PDF but are misspelled or in the wrong place, such as `encrypton` or `userPassword` outside of `encryption`, fail instead of writing a PDF that is open to everyone. [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- `initialView={true}` or another value that is no object fails with a valid example. [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- `debugLayout` draws the boxes of the layout over the pages, with their padding and margin, to see why something is where it is. It is an option of a render, of `configurePdf()` and `createEngine()`, and a property of `<Document>`, and also works in the live preview. The layout stays the same, and the result has a `DEBUG_LAYOUT` warning ([guide](docs/usage.md#see-the-boxes-of-the-layout)). [#573](https://github.com/RentnerKev/RentnerPDF/pull/573)

### Opening the PDF

- `initialView` on `<Document>` tells the reader how to open the PDF: at which page and zoom, with one or two pages side by side, with the bookmarks, thumbnails or attachments in the sidebar, or with the print dialog. Every reader follows only a part of it; the [guide](docs/usage.md#how-the-pdf-opens) lists what Chrome, Edge and Firefox do. [#574](https://github.com/RentnerKev/RentnerPDF/pull/574)
- `<PdfViewer>` follows the page, zoom, arrangement and sidebar tab that a PDF asks for, also in PDFs of other programs, where your app does not set them itself. `initialView={false}` opens every PDF the same way, as before. `openPdf()` has them as `initialView` of the document. [#574](https://github.com/RentnerKev/RentnerPDF/pull/574)
- `modificationDate` on `<Document>` sets the date of the last change. Without it, it is still the `creationDate`. [#574](https://github.com/RentnerKev/RentnerPDF/pull/574)

### Fonts

- `font-['Poppins'] font-semibold` finds the file with that weight, also if the web font names it `Poppins SemiBold` and does not say that the weights belong together. The same goes for italics and widths. Names such as `font-['Poppins_SemiBold']` keep working ([guide](docs/usage.md#fonts-and-fallback)). [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)
- If the first registered font is such a file, text without a family now uses all registered weights of its family. Before, it used that one file for every weight. A first font with another width, such as `Example Condensed`, is still used on its own. [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)
- A file such as `Noto Sans SemiBold` adds its weight to the bundled Noto Sans. A file that is just called `Noto Sans` still replaces it. [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)
- `font-thin` and `font-extralight` tell files apart that both state a weight of 250, as many Google Fonts do. [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)
- The `UNREGISTERED_FONT` warning lists the weights of the registered families. [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)

### Labels in texts

- A `<Text>` or `<Link>` inside of a `<Text>` can have padding, borders, rounded corners, margins, shadows and rings, for labels, badges and keys in a sentence. The text makes room for them, and a label that wraps is open where its line ends, as in browsers ([guide](docs/usage.md#labels-in-a-text)). [#576](https://github.com/RentnerKev/RentnerPDF/pull/576)
- Existing documents change where inline text already had such classes, which had no effect before. The corners of its background are round now, and its padding takes up space. Without them, documents look the same. [#576](https://github.com/RentnerKev/RentnerPDF/pull/576)
- Classes that do nothing on inline text, such as `inline-flex`, `w-10`, `text-center` or `break-all`, give a `NO_EFFECT` warning. It is not an error in strict mode. [#576](https://github.com/RentnerKev/RentnerPDF/pull/576)

### Images behind boxes

- `background` puts an image or an SVG behind a `Page`, `View`, `Header`, `Footer`, `Link`, `Keep`, `Row` or `Cell`, for example a photo with a heading on it or a pattern of dots. `bg-cover`, `bg-contain`, `bg-size-[…]`, `bg-center` and the other places, `bg-no-repeat` and the other ways to repeat work as in Tailwind CSS. The PDF contains the image once, however often it is repeated ([guide](docs/usage.md#images-behind-boxes)). [#570](https://github.com/RentnerKev/RentnerPDF/pull/570)

### Lists

- **`<List>` and `<ListItem>`** write a list without classes: bullets, or numbers with `<List ordered>`, and the room for them in front of the items. An item takes text, other components such as a nested `<List>`, or both: `<ListItem>Clean these parts: <List>…</List></ListItem>`. `className` changes the markers and the spacing, and `gap-2` works without `flex`. As functions, they are `list()` and `listItem()` ([guide](docs/usage.md#lists)). [#602](https://github.com/RentnerKev/RentnerPDF/pull/602)
- Text directly in a list says that it belongs inside `<ListItem>`. [#602](https://github.com/RentnerKev/RentnerPDF/pull/602)
- Lists have markers now: `list-disc`, `list-decimal`, `list-[lower-alpha]` and the other types of CSS on a `<View role="list">`, in front of the items or inside of them, with `marker:*` for their color and font. Lists can be nested, start at any number and go on on the next page. Tagged PDFs say how a list is numbered ([guide](docs/usage.md#lists)). [#569](https://github.com/RentnerKev/RentnerPDF/pull/569)
- `<Text role="listitem">` is an item of a list, without a `View` around it. [#569](https://github.com/RentnerKev/RentnerPDF/pull/569)

### Notes

- `<Note>` adds a comment for the reader of the PDF: an icon that opens a window with the text, with a `title`, a `color` and a `date`. In a `Text` it is next to the text before it, and in a `Page`, box or `Cell` in the corner. It takes no space, so the layout stays the same. Both JSX paths have it, `note()` creates it without JSX, and it is allowed in PDF/A and PDF/UA ([guide](docs/usage.md#notes)). [#575](https://github.com/RentnerKev/RentnerPDF/pull/575)

### Form fields

- Fields to fill in are components now: `<TextField>`, `<CheckboxField>`, `<RadioField>`, `<SelectField>`, `<ListField>` and `<ButtonField>`. They take part in the layout, in grids and tables and over page breaks. Both JSX paths have them, and `formField()` creates them without JSX. The live preview shows them, and the PDF viewer fills them in ([guide](docs/usage.md#form-fields)). [#568](https://github.com/RentnerKev/RentnerPDF/pull/568)
- Every field draws its `label`: above it, or beside a box to tick. `<RadioField options>` is a whole group of choices. `className` styles the field, `classNames={{ root, label }}` the parts around it, and `hideLabel` leaves the label out for a layout of your own. Screen readers say it in every case. [#596](https://github.com/RentnerKev/RentnerPDF/pull/596)
- Names from HTML such as `defaultValue`, `disabled` or `multiple` on a `<SelectField>` fail with a message that names the right property. [#596](https://github.com/RentnerKev/RentnerPDF/pull/596)
- `Document.formFields` also takes choices, lists and buttons, and text fields can have several lines, a maximum length or hide a password. Existing documents look the same. [#568](https://github.com/RentnerKev/RentnerPDF/pull/568)
- The PDF viewer fills in passwords and lists with several values, which it only showed before. A list with several values has one per line in `onFormChange`, and `multiple` in `PdfFormField` marks it. [#568](https://github.com/RentnerKev/RentnerPDF/pull/568)
- A saved form keeps the size, color and alignment that the PDF sets for the text of a field, and the background of a field that the PDF describes. Before, new text was always black, at the left and at most 12 pt tall. [#568](https://github.com/RentnerKev/RentnerPDF/pull/568)

### QR codes

- `<QrCode value="https://example.com" />` draws a link, a contact or any other text as a QR code, on both JSX paths and as `qrCode()`. The package creates the code itself, without a library. It is sharp at every size, takes the text color, and has four levels of error correction ([guide](docs/usage.md#qr-codes)). [#567](https://github.com/RentnerKev/RentnerPDF/pull/567)
- A code without `alt` is described by its `value` in tagged PDFs, or as "QR code" if nobody wants to hear the value, such as a contact or a payment. [#602](https://github.com/RentnerKev/RentnerPDF/pull/602)
- `<InvoicePaymentCode>` shows the QR code that fills in the transfer of an invoice in a banking app, with the account, the amount and the reference ([guide](docs/recipes/zugferd.md#qr-code-for-the-transfer)). [#567](https://github.com/RentnerKev/RentnerPDF/pull/567)

### E-invoices

- **A whole invoice from one component.** `<InvoiceDocument invoice={invoice} letterhead={file('letterhead.pdf')} />` is the finished e-invoice as PDF/A-3b with its Factur-X XML: the address for the window of an envelope, the lines, the totals, the payment terms, a QR code for the transfer and page numbers, in German or English. It takes a `logo` instead of a letterhead, an `intro` and an `outro`, your own classes, and `profile="XRECHNUNG"`. `invoiceDocument()` is the function for files without JSX. For a layout of your own, `eInvoice={invoice}` on `Document` is enough now ([recipe](docs/recipes/zugferd.md#the-page)). [#609](https://github.com/RentnerKev/RentnerPDF/pull/609)
- **Write VAT and units in plain words.** `tax: 19` and `unit: 'hour'` replace `tax: { category: 'S', rate: 19 }` and `unitCode: 'HUR'`. Sales without VAT have names, such as `tax: 'reverse-charge'` or `tax: 'export'`, and a line without a unit counts in units of one. A wrong name gets a suggestion, and `tax: 0` lists the names. The codes keep working, and the finished invoice still contains them ([VAT](docs/recipes/zugferd.md#vat-categories), [units](docs/recipes/zugferd.md#units)). [#608](https://github.com/RentnerKev/RentnerPDF/pull/608)
- **Cancel or correct an invoice with one call.** `createCreditNote(invoice, { number, issueDate })` credits an invoice, all of it or only the `lines` that you pass, and `createCorrection(invoice, { number, issueDate, lines })` replaces it. Both name the invoice, keep its parties and references, and take every field of `createInvoice()`. A credit note has nothing that asks the buyer to pay ([recipe](docs/recipes/zugferd.md#credit-notes-and-corrected-invoices)). [#610](https://github.com/RentnerKev/RentnerPDF/pull/610)
- **Show the mistakes in an invoice without a `try`.** `createInvoice(draft, { onError: (error) => showIssues(error.issues) })` gives all of them to a form, each with its `path` and `message`, and returns `undefined`. `error.issues` is a list on every `INVOICE_INVALID` error, also of `invoiceToXml()` and `eInvoice` ([recipe](docs/recipes/zugferd.md#mistakes-in-an-invoice)). [#610](https://github.com/RentnerKev/RentnerPDF/pull/610)
- A credit note without `payment` can be an XRechnung. Its XML says that the way of payment is not defined. Before, it failed with `BR-DE-1`. [#610](https://github.com/RentnerKev/RentnerPDF/pull/610)
- **`openInvoice(file)` opens a received invoice**, a PDF or XML, in Node.js, Bun, Cloudflare Workers and browsers. `received.invoice.number` and all other fields are plain values with the names of `createInvoice()`, `validate()` separates errors from warnings, and `toReport()` and `toPdf()` always belong to this invoice. A file without an invoice, a damaged one or a PDF with a password gives a `code` and a `message` instead of an exception ([guide](docs/usage.md#received-invoices)). The functions for the single steps stay as they are. [#601](https://github.com/RentnerKev/RentnerPDF/pull/601)
- `readXmlInvoice()` and `validateXmlInvoice()` say that a file is a PDF and name `openInvoice()`. Before, they said "The XML is not valid utf-8". The `UNSUPPORTED_PDF` error of an encrypted PDF has `details.reason` `'encrypted'`. [#601](https://github.com/RentnerKev/RentnerPDF/pull/601)
- `createInvoice()` reports fields that it does not know, for example a `discount` on a line. Before, it ignored them, and the invoice lacked their values without an error. The mistake has the path of the field, a suggestion for a close name such as `postcode`, and comes in the same `INVOICE_INVALID` error as all others. If you pass objects with data of your own, such as a database row, take out those fields first. Fields with the value `undefined` and the calculated fields of a finished invoice are allowed ([guide](docs/recipes/zugferd.md#mistakes-in-an-invoice)). [#559](https://github.com/RentnerKev/RentnerPDF/pull/559)
- Invoices can have discounts, charges and a prepaid amount. A line takes `allowances` and `charges` with an amount or a `percentage`, the invoice takes `charges`, such as shipping, besides its `allowances`, and `prepaidAmount` reduces the amount due. `totals` has the new fields `chargeTotal` and `prepaidAmount`, the components show all of it in English and German, and the XML contains it in CII and UBL ([guide](docs/recipes/zugferd.md#discounts-charges-and-a-down-payment)). [#560](https://github.com/RentnerKev/RentnerPDF/pull/560)
- An allowance without a `reason` and `reasonCode` gets the code `95` for a discount. Before, writing the invoice failed with `BR-33`. [#560](https://github.com/RentnerKev/RentnerPDF/pull/560)
- Invoices can name the order, contract, project and despatch advice, the invoicing period and a delivery address. A line can have a description, a period, the article numbers of the seller and the buyer, and a standard number such as a GTIN. The new component `<InvoiceReferences>` shows the references and the period, `<InvoiceParty party="delivery">` the delivery address, and `<InvoiceLines>` the details of each line ([guide](docs/recipes/zugferd.md#order-delivery-and-item-details)). [#561](https://github.com/RentnerKev/RentnerPDF/pull/561)
- `type: 'corrected-invoice'` writes an invoice that takes the place of one that was already sent, and `precedingInvoices` names the invoices that a document corrects, credits or settles. The new component `<InvoiceTitle>` shows the type and number of the invoice as a heading, and `<InvoiceReferences>` the preceding invoices ([guide](docs/recipes/zugferd.md#credit-notes-and-corrected-invoices)). [#562](https://github.com/RentnerKev/RentnerPDF/pull/562)
- `tax` also takes the VAT categories `K` for deliveries to companies in other EU countries, `G` for exports and `O` for sales outside the scope of VAT. The exemption reason code is set by default, `<InvoiceNotes>` shows the reason in English or German, and what the rules require, such as both VAT identifiers and the delivery address, is reported with the path of the input ([guide](docs/recipes/zugferd.md#vat-categories)). [#564](https://github.com/RentnerKev/RentnerPDF/pull/564)
- `validateInvoice()` and the outputs name the input whose exemption reason is missing or wrong, such as `lines[0].tax.exemptionReason`. Before, they named an entry of `taxBreakdown`, which the input does not have. [#564](https://github.com/RentnerKev/RentnerPDF/pull/564)
- `payment` with `meansCode: '59'` describes a SEPA direct debit with its mandate, the creditor identifier and the account of the buyer. `<InvoicePaymentTerms>` then says when the amount will be collected, and shortens the account of the buyer unless `fullDebitedIban` is set ([guide](docs/recipes/zugferd.md#sepa-direct-debit)). [#563](https://github.com/RentnerKev/RentnerPDF/pull/563)

### Licenses

- `THIRD_PARTY_NOTICES.md` in the packages also names the Adobe Glyph List, pdf.js, Apache PDFBox, OpenJPEG, tiny-skia, kurbo and pdf-writer, whose code or data is part of the engines. The license of RentnerPDF stays the same. [#595](https://github.com/RentnerKev/RentnerPDF/pull/595)

### Behavior changes

Existing documents and apps can behave differently. Documents without the cases below keep their output, apart from the version in the producer entry:

- **`<PdfPreview document>`:** it shows the live preview. Before, it showed the PDF in an `<iframe>`, which still works with the `url` of `usePdf()` and an `<iframe>` of your own ([guide](docs/usage.md#pdf-files-in-the-page)). `debounceMs` and the attributes of the `<iframe>` are gone, and an `engine` of your own needs `renderPreview()`. [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)
- **Your own copy of the render worker:** if you host its script yourself, update it together with the package. A worker of an older version reports that it cannot encrypt PDFs or render React components, and it rejects documents that use other new features, such as `initialView`. Documents without them work as before. [#566](https://github.com/RentnerKev/RentnerPDF/pull/566) · [#603](https://github.com/RentnerKev/RentnerPDF/pull/603)
- **Options that do not exist:** they give an `UNKNOWN_OPTION` warning. Options that are meant to protect a PDF but are misspelled or in the wrong place make the render fail. [#598](https://github.com/RentnerKev/RentnerPDF/pull/598)
- **First view of the viewer:** `<PdfViewer>` opens a PDF at the page, zoom, arrangement and sidebar tab that the file asks for, where your app does not set them. `initialView={false}` keeps the behavior of v1.4.0. [#574](https://github.com/RentnerKev/RentnerPDF/pull/574)
- **Classes on inline text:** padding, borders, margins, rounded corners and shadows of a `<Text>` or `<Link>` inside a `<Text>` now show and take up space. Other classes that do nothing there give a `NO_EFFECT` warning. [#576](https://github.com/RentnerKev/RentnerPDF/pull/576)
- **Registered fonts:** if the first registered font is one weight of a family, such as `Poppins SemiBold`, text without a family uses all registered weights of that family. A `Noto Sans SemiBold` adds its weight to the bundled Noto Sans instead of replacing it. [#571](https://github.com/RentnerKev/RentnerPDF/pull/571)
- **Saved forms:** text that is filled in keeps the size, color and alignment that the PDF sets for the field. PDFs that RentnerPDF writes with `formFields` have other bytes and look the same. [#568](https://github.com/RentnerKev/RentnerPDF/pull/568)
- **Wrong passwords:** opening a PDF ends with `INCORRECT_PASSWORD` after 100 wrong answers of `onPassword`. [#600](https://github.com/RentnerKev/RentnerPDF/pull/600)
- **Unknown fields of an invoice:** the experimental `createInvoice()` reports them as mistakes. Before, it ignored them. [#559](https://github.com/RentnerKev/RentnerPDF/pull/559)
- **Types:** `ImageSource`, `SvgSource`, `AttachmentSource` and the `src` of a letterhead also allow the result of `file()`. `FormField`, `TextRole`, `RentnerPdfWarningCode` and the experimental types `InvoiceType`, `InvoiceTaxCategory` and `InvoicePaymentInput` have more values, so give a `switch` over them a `default` branch. The helper type `XmlInvoiceFields` is gone. [#563](https://github.com/RentnerKev/RentnerPDF/pull/563) · [#564](https://github.com/RentnerKev/RentnerPDF/pull/564) · [#565](https://github.com/RentnerKev/RentnerPDF/pull/565) · [#568](https://github.com/RentnerKev/RentnerPDF/pull/568) · [#598](https://github.com/RentnerKev/RentnerPDF/pull/598) · [#599](https://github.com/RentnerKev/RentnerPDF/pull/599)

### Performance measurements

v1.4.0 and v1.5.0 ran on the same GitHub Actions runner for each scenario group, the batch of 10,000 invoices and the HTTP server in eight rounds in which the releases took turns at running first. All 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.4.0 run, so v1.4.0 keeps its published figures. This release adds many features and is about 2 % slower, also for documents that use none of them. On that basis, throughput for 10,000 invoices was 1,822.8 against 1,858.2 documents per second with a peak of 132.5 against 127.4 MiB, and the HTTP invoice server handled 3,785.3 against 3,861.5 PDFs per second with the same p99 timer drift of 0.93 ms. An invoice took about 2 to 3 % more CPU time on Node.js and 2 % more on Bun. The native Node.js warm median was 254.4 against 248.6 ms for the 500-page statement and 32.5 against 31.4 ms for 100 pages of text. [#616](https://github.com/RentnerKev/RentnerPDF/pull/616)

In WebAssembly, an invoice takes 1.2 % more operations than in v1.4.0, a table with 10,000 rows 0.8 % and the 500-page statement 0.6 %, because the engine checks each box for what is new, such as markers, notes and background images. The start of a process shows more of a difference. Over all documents and both engines, the first PDF appears a median of 7 % later with Node.js and 6 % later with Bun. The one-page invoice on the native engine differs more, with 187 instead of 173 ms (9 %) and 56 instead of 48 ms (16 %). The package loads 190 kB more JavaScript, and the engines are larger, 11.6 instead of 11.1 MB for Windows x64 and 6.6 instead of 6.1 MB for WebAssembly before compression. Rendered repeatedly after that, this invoice had a warm median of 1.37 instead of 1.10 ms with native Node.js. In a separate measurement with new processes on a laptop, renders 10 to 50 took 10 to 11 % longer and those after the 1,000th 0 to 6 %. [#616](https://github.com/RentnerKev/RentnerPDF/pull/616)

E-invoices are measured once per release, without rounds. Their rate was between 6 % lower and 2 % higher than with v1.4.0, and the peak memory with native Node.js was about 20 to 30 MiB higher. `createInvoice()` takes about 0.01 ms longer, because it checks allowances, charges, tax cases and payment details too. The [S8 e-invoice table](docs/benchmarks.md#s8-e-invoices) lists every case. [#616](https://github.com/RentnerKev/RentnerPDF/pull/616)

The viewer is as fast as in v1.4.0. Both ran in turns in the same browser, and the figures are projected onto the published v1.4.0 run as well. Over localhost, the one-page invoice, the 100-page report and the 500-page statement took 150, 178 and 196 ms, against 152, 173 and 192 ms for v1.4.0 and 183, 183 and 204 ms for PDF.js. Over a simulated connection with 10 Mbit/s and 50 ms per request, they took 615, 661 and 750 ms, against 613, 660 and 750 ms. Drawing a page took 4.5 to 7.3 ms at 100%, against 4.6 to 7.3 ms. The live preview with the engine in a Web Worker shows an edit of the two-page invoice after a median of 16.2 against 16.6 ms and of the report after 64.0 against 63.7 ms. None of these differences is clear. The [viewer comparison](docs/benchmarks.md#pdf-viewers) lists every document, and the [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps. [#616](https://github.com/RentnerKev/RentnerPDF/pull/616)

## v1.4.0

[v1.3.3...v1.4.0](https://github.com/RentnerKev/RentnerPDF/compare/v1.3.3...v1.4.0)

### Highlights

- **Use more of Tailwind's looks.** Opacity, linear, radial and conic gradients, shadows and rings, and boxes that are rotated, scaled, moved or skewed now render, with the class names and values of Tailwind CSS 4. The PDF, the viewer and the live preview show the same result. Of the 23,521 classes that Tailwind suggests, 12,482 instead of 8,900 render. [#463](https://github.com/RentnerKev/RentnerPDF/pull/463) · [#465](https://github.com/RentnerKev/RentnerPDF/pull/465) · [#478](https://github.com/RentnerKev/RentnerPDF/pull/478) · [#479](https://github.com/RentnerKev/RentnerPDF/pull/479)
- **Lay out content in columns.** `columns-*` sets terms and conditions or a newsletter in columns that go on on the next page and are balanced where the content ends. `space-*` and `divide-*` put space and lines between children, also between the rows of a table. [#480](https://github.com/RentnerKev/RentnerPDF/pull/480) · [#484](https://github.com/RentnerKev/RentnerPDF/pull/484)
- **Write headers and footers as components.** `<Header>` and `<Footer>` are written inside `<Page>`, above and below the content, also as components of your own. [#507](https://github.com/RentnerKev/RentnerPDF/pull/507)
- **Answer requests in one line.** `pdfResponse()` renders a document and answers a route with it. For the live preview, `<PdfPreview render="/api/invoice-preview" />` names the route, and `previewResponse()` answers it. [#512](https://github.com/RentnerKev/RentnerPDF/pull/512) · [#521](https://github.com/RentnerKev/RentnerPDF/pull/521)
- **Render in the browser without a setup.** `usePdf(document)` and `<PdfPreview document={document} />` start the worker of the package, without a worker file or an engine of your own. `<PdfDownload>` is a button that renders and saves a PDF, and `error` shows what went wrong. [#534](https://github.com/RentnerKev/RentnerPDF/pull/534) · [#535](https://github.com/RentnerKev/RentnerPDF/pull/535) · [#536](https://github.com/RentnerKev/RentnerPDF/pull/536)
- **Set up less.** The Vite plugin serves the WebAssembly engine and the default fonts, so no files need to be copied. WOFF2 and WOFF fonts and `data:` URLs work without a conversion. [#516](https://github.com/RentnerKev/RentnerPDF/pull/516) · [#517](https://github.com/RentnerKev/RentnerPDF/pull/517) · [#520](https://github.com/RentnerKev/RentnerPDF/pull/520)
- **See changes at once.** In `vite dev`, an open page shows the change of a PDF document without a reload, and typed text stays. [#525](https://github.com/RentnerKev/RentnerPDF/pull/525)
- **Find mistakes sooner.** A wrong setup is explained in words, and unknown properties, font families that are not registered and misspelled classes show up in the console during development. [#518](https://github.com/RentnerKev/RentnerPDF/pull/518) · [#522](https://github.com/RentnerKev/RentnerPDF/pull/522) · [#523](https://github.com/RentnerKev/RentnerPDF/pull/523) · [#524](https://github.com/RentnerKev/RentnerPDF/pull/524)
- **Write e-invoices with less input.** One `tax` covers all lines, amounts can be numbers, and one error names every mistake with its path. The printed invoice says "3 hours" instead of "3 HUR". The checks are technical and do not replace a legal or tax assessment. [#506](https://github.com/RentnerKev/RentnerPDF/pull/506) · [#509](https://github.com/RentnerKev/RentnerPDF/pull/509) · [#513](https://github.com/RentnerKev/RentnerPDF/pull/513)
- **Rely on more stable APIs.** `renderToStream()`, `onProgress`, `getInvoiceFile()` and the Vite plugin `rentnerPdf()` are no longer experimental, so SemVer applies to them. [#486](https://github.com/RentnerKev/RentnerPDF/pull/486) · [#538](https://github.com/RentnerKev/RentnerPDF/pull/538)
- **Change two import paths.** `@rentnerkev/pdf/worker` and `@rentnerkev/pdf/tailwind-merge` are removed. Import `createWorkerEngine`, `serveRenderWorker`, `rentnerPdfMergeConfig` and `isLineCount` from `@rentnerkev/pdf` instead; nothing else about them changes. [#539](https://github.com/RentnerKev/RentnerPDF/pull/539)

### Styling

- `opacity-*` and `style={{ opacity }}` fade a page, box, text, picture, table, row or cell with everything in it as one picture, so overlapping parts do not show through each other. With `opacity-0`, the text stays in the document and can be selected ([guide](docs/usage.md#opacity)). [#463](https://github.com/RentnerKev/RentnerPDF/pull/463)
- `bg-linear-*`, `bg-radial-*` and `bg-conic-*` paint gradients behind pages, boxes, text, rows and cells, with stops, angles, centers, color spaces and transparent colors. A box that continues on the next page has one gradient over its whole height. All three kinds work in every PDF/A level ([guide](docs/usage.md#gradients)). [#465](https://github.com/RentnerKev/RentnerPDF/pull/465)
- `rotate-*`, `scale-*`, `translate-*`, `skew-*` and `origin-*` transform a box with everything in it, for example for a diagonal "Draft" stamp. As in browsers, the boxes around it do not move. Links and bookmarks follow the box, and its text can still be selected and searched ([guide](docs/usage.md#transforms)). [#478](https://github.com/RentnerKev/RentnerPDF/pull/478)
- `shadow-*`, `inset-shadow-*`, `ring-*` and `inset-ring-*` draw shadows and rings along rounded corners. Soft shadows stay smooth at every zoom level, and boxes of one size share the description of their shadow in the PDF ([guide](docs/usage.md#shadows-and-rings)). [#479](https://github.com/RentnerKev/RentnerPDF/pull/479)
- `columns-*` takes a number, a width or both and works on `View`, `Text`, `Cell` and `Page` and in headers and footers. All rules for page breaks also apply to columns, and `break-before-column` starts the next one ([guide](docs/usage.md#columns)). [#480](https://github.com/RentnerKev/RentnerPDF/pull/480)
- `space-x-*`, `space-y-*`, `divide-x` and `divide-y` apply to every child but the last, and the classes of a child win. `divide-y` on a `<Table>` draws lines between its rows, `divide-x` on a `<Row>` between its cells ([guide](docs/usage.md#space-and-lines-between-children)). [#484](https://github.com/RentnerKev/RentnerPDF/pull/484)
- `decoration-*` draws double, dotted, dashed and wavy lines and sets their thickness, and `underline-offset-*` moves an underline ([guide](docs/usage.md#lines-under-over-and-through-text)). [#485](https://github.com/RentnerKev/RentnerPDF/pull/485)
- `justify-items-*`, `justify-self-*` and `place-*` align the items of a `grid`. The `-safe` classes, such as `justify-center-safe`, keep the start of content visible that does not fit ([guide](docs/usage.md#aligning-items)). [#485](https://github.com/RentnerKev/RentnerPDF/pull/485)
- `invisible` keeps the space of a box and leaves its content out of the PDF, also out of the text, tags and bookmarks. `visible` inside of it shows an element again ([guide](docs/usage.md#invisible-boxes)). [#485](https://github.com/RentnerKev/RentnerPDF/pull/485)

### Stable APIs

- `renderToStream()`, `onProgress` and `getInvoiceFile()` follow SemVer from this release on, in the root entry, on engines and, for `getInvoiceFile()`, in Cloudflare Workers. The guide says what is promised for [streams](docs/usage.md#streams) and [progress](docs/usage.md#progress). [#486](https://github.com/RentnerKev/RentnerPDF/pull/486)
- Each chunk of `renderToStream()` has memory of its own and can be transferred to a worker. Before, the chunks shared one buffer, and the stream failed after the first transfer. [#486](https://github.com/RentnerKev/RentnerPDF/pull/486)
- `rentnerPdf()` from `@rentnerkev/pdf/vite` follows SemVer from this release on, with its option `client` and the default `'error'`. When Vite or Nitro change, the plugin adapts and your configuration stays as it is. The hooks of the returned object are internal and no longer part of its type, so a new version of Vite cannot break the type check of your configuration. The guide says [what is promised](docs/usage.md#browser-assets). [#538](https://github.com/RentnerKev/RentnerPDF/pull/538)

### Pages and tables

- `<Header>` and `<Footer>` are written inside `<Page>`, also as the root of your own component such as `<ReportHeader />`. `on="first"`, `"last"`, `"odd"` or `"even"` limits them to those pages, and without children these pages have none. The props `header`, `footer`, `first`, `last`, `odd` and `even` of `<Page>` keep working ([guide](docs/usage.md#page-templates-and-placeholders)). [#507](https://github.com/RentnerKev/RentnerPDF/pull/507)
- `totals="Total"` and `runningTotals="Subtotal"` label the totals row and both running-total rows of a `<Table>`. In the object of `runningTotals`, `label` names both rows, for example together with `className`; `carryForwardLabel` and `broughtForwardLabel` still name them one by one. A `sum` column that neither prop shows now gives a `NO_EFFECT` warning, which stays a warning with `strict` ([guide](docs/usage.md#tables)). [#511](https://github.com/RentnerKev/RentnerPDF/pull/511)
- Page sizes take units: `size={{ width: '100mm', height: '62mm' }}`. `mm`, `cm`, `in`, `pt` and `px` work, and numbers stay points. New named sizes are `A0`, `A1`, `A2`, `A6`, `B4`, `B5` and `Tabloid` ([guide](docs/usage.md#document-and-page)). [#512](https://github.com/RentnerKev/RentnerPDF/pull/512)
- `numberFormat('de-DE', 'EUR')` returns the `format` of a table column for amounts as a locale writes them, and `formatAmount(123456, format)` writes a single amount like the cells of the table ([guide](docs/usage.md#element-tables)). [#512](https://github.com/RentnerKev/RentnerPDF/pull/512)
- `<Image src>`, `<Svg src>`, `createEngine({ fonts })` and `registerFont()` take `data:` URLs, so `import photo from './photo.jpg?inline'` puts a picture on the page without a conversion. Other URLs and paths still fail before rendering, and the messages name both kinds of sources. [#516](https://github.com/RentnerKev/RentnerPDF/pull/516)

### Fonts

- `createEngine({ fonts })` and `registerFont()` take WOFF2 and WOFF files, static and variable, on the native and the WebAssembly engine, in the worker and in the viewer, there also as `formFonts`. The PDF looks the same as with the uncompressed font, and `limits.maxFontBytes` also applies to the unpacked font. The package still has no dependencies; the WebAssembly engine grows by about 3 % ([guide](docs/usage.md#fonts-and-fallback)). [#500](https://github.com/RentnerKev/RentnerPDF/issues/500)
- Several files of one family, weight and style work together, such as `latin` and `latin-ext` of Google Fonts: characters that the first file lacks come from the next one. Before, only the first file was used. [#500](https://github.com/RentnerKev/RentnerPDF/issues/500)

### Server

- `pdfResponse(request, <Invoice />, { filename })` answers a route in one call: it renders the document, sets the headers for any file name and stops the render when the client leaves. `pdfResponse(pdf, { filename })` does the same for a finished PDF or a stream, and `download: true` saves the PDF as a file. It comes from `@rentnerkev/pdf` and `@rentnerkev/pdf/react` ([guide](docs/usage.md#pdf-responses)). [#512](https://github.com/RentnerKev/RentnerPDF/pull/512)
- `renderDetailed()` and `renderToStream()` exist next to `render()` in `@rentnerkev/pdf` and use its default engine. [#512](https://github.com/RentnerKev/RentnerPDF/pull/512)
- A Cloudflare Worker that imports only `readXmlInvoice()` or `validateXmlInvoice()` keeps the bundled WebAssembly module of the reader. The bundler dropped it before, and the call failed with an invalid URL. [#512](https://github.com/RentnerKev/RentnerPDF/pull/512)

### Browser

- Rendering in the browser needs no worker file and no engine. `usePdf(document)` and `<PdfPreview document={document} />` start the worker that now comes with the package, and all of them on a page share it. If it cannot start, the next render tries again. `createWorkerEngine({ fonts })` is only for your own fonts, theme or limits and needs no `worker` either; if a file of the engine cannot load, the error names the file and the setup it needs. Your own `worker`, `engine` and `serveRenderWorker()` keep working. Apps that render only on the server ship no more files ([guide](docs/usage.md#pdf-files-in-the-page)). [#534](https://github.com/RentnerKev/RentnerPDF/pull/534)
- `<PdfDownload document={document} fileName="invoice.pdf">Download</PdfDownload>` (experimental) is a button that renders a document in the browser and saves the PDF. It replaces `usePdf()` with a link and a branch for each state. Nothing renders or loads before the click. While the PDF renders, the button shows `fallback`, and `error` appears next to it when the render fails. It comes from `@rentnerkev/pdf/react` ([guide](docs/usage.md#pdf-files-in-the-page)). [#535](https://github.com/RentnerKev/RentnerPDF/pull/535)
- `<PdfPreview>` takes `error`, a node or a function of the error. It shows in place of `fallback` when a render fails before there is something to show, which left "Rendering …" on the page before. `onError` now works with `document` too, and as an option of `usePdf()`, so your page can report a failed update while the previous PDF stays visible. [#536](https://github.com/RentnerKev/RentnerPDF/pull/536)
- The Vite plugin `rentnerPdf()` serves the WebAssembly engine and the default fonts to pages and workers that render in the browser: in `vite dev` and as files of the build, with any `base`. `createWorkerEngine()` works without copied files and without `assetBaseUrl`, as in Next.js, and pages with `createInvoice()`, `readXmlInvoice()` or `validateXmlInvoice()` load their WebAssembly module the same way. Apps that render only on the server ship no more files. Apps that copy the files themselves can remove the copies and `assetBaseUrl`; both keep working ([guide](docs/usage.md#browser-assets)). [#517](https://github.com/RentnerKev/RentnerPDF/pull/517)
- `<PdfPreview input={draft} render="/api/invoice-preview" />` names the route, and `previewResponse(request, (input) => <Invoice {...input} />)` answers it. They replace the `fetch()` call, the parsing of its body and the headers that every live preview needed. The callback checks the input and can return a `Response` of its own; a cancelled request stops the render, and no cache keeps the pages of a draft unless you set another `cache-control`. `previewResponse()` comes from `@rentnerkev/pdf` and `@rentnerkev/pdf/react`. A function as `render`, `renderPreview()` and `renderToPreview()` keep working ([guide](docs/usage.md#live-preview)). [#521](https://github.com/RentnerKev/RentnerPDF/pull/521)
- In `vite dev`, an open page follows the changes of a PDF document. After a change of a component, the tokens or the data of a PDF, `<PdfViewer>` loads its URL again and stays at its page, and `<PdfPreview>` renders again. The page does not reload, so typed text stays. `rentnerPdf()` in the Vite config is all it takes, and builds do not change ([guide](docs/usage.md#live-preview)). [#493](https://github.com/RentnerKev/RentnerPDF/issues/493)
- `PdfViewer` shows the first page of a PDF sooner. It starts its worker and the request for the PDF with its first render, evaluates the parts of a large PDF in memory, and requests less that the first page does not need. The start of the second page comes along when a request is due anyway. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)
- `PdfViewer` and `openPdf()` add less code to a page: `openPdf()` has 28 instead of 58 KB before compression, and `PdfViewer` about 30 KB less. What lays out a `{ document }` source loads with the first one. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)
- The invoice tab of `PdfViewer` fits into narrow viewers, such as on a phone: its text wraps, a wide table scrolls on its own, and in a viewer of up to 560 px the tab covers the pages until you go to one. Wider viewers look as before. [#461](https://github.com/RentnerKev/RentnerPDF/pull/461)

### E-invoices

- The invoice components print what the reader of an invoice understands: "3 hours" or "3 Stunden" instead of "3 HUR", the totals without repeated amounts, the name of a country instead of its code, and an IBAN in groups of four characters. The invoice tab of the viewer uses the same names of units, now also with English plurals such as "2 units (C62)". The XML stays the same. `<InvoiceTotals allRows>` shows every total, and `<InvoiceParty heading={false}>` leaves out the heading "Seller" or "Buyer" ([guide](docs/recipes/zugferd.md#what-the-components-show)). [#506](https://github.com/RentnerKev/RentnerPDF/pull/506)
- An invoice needs less input. `tax` on the invoice is the VAT of every line and allowance without its own. Quantities, prices, rates and allowances take numbers besides decimal strings, and `85.1` is exactly 85.1; the result of a floating-point calculation such as `0.1 + 0.2` fails with a message that suggests rounding it. A `Document` with `eInvoice` gets the issue date of the invoice, at midnight UTC, as its creation date unless it sets `creationDate`; it failed without one before. The editor completes the common codes of `unitCode`. Existing invoices give the same PDF and XML ([guide](docs/recipes/zugferd.md#the-invoice)). [#509](https://github.com/RentnerKev/RentnerPDF/pull/509)
- One error names every mistake of an invoice. `createInvoice()` reads the whole input, and `eInvoice` and `invoiceToXml()` check all basic rules, before they fail with `INVOICE_INVALID`. The message and `details.issues` list each mistake with its rule and the path of the input. The messages say what is expected, with an example, and suggest a code for a value such as "Std.", "hour", "Euro" or "Germany" ([guide](docs/recipes/zugferd.md#mistakes-in-an-invoice)). [#513](https://github.com/RentnerKev/RentnerPDF/pull/513)

### Layout

- Grid items that are as wide as their content, for example with `w-fit` or `ml-auto`, leave room for their margins when the content wraps, as in browsers. An item with `w-fit mx-[10pt]` in a column of 60 pt is now 40 pt wide; before, it was 60 pt wide and stuck out of the column. Documents with such items look different, all others keep their output. [#491](https://github.com/RentnerKev/RentnerPDF/issues/491)
- Children of a `flex-col` box that are as wide as their content, for example with `w-fit`, `self-start`, `ml-auto` or `items-start` on the box, leave room for their margins in the same way. A child with `w-fit mx-[10pt]` in a box of 60 pt is now 40 pt wide when its content wraps; before, it was 60 pt wide and stuck out of the box. Documents with such children look different, all others keep their output. [#519](https://github.com/RentnerKev/RentnerPDF/pull/519)
- Boxes with an `aspect-*` class keep their ratio in more places, as in browsers. In a `flex-col` box, `min-w-*` and `max-w-*` also limit the height that the content asks for: `aspect-square w-fit max-w-[48pt]` is now 48 × 48 pt also with a text that needs more room and sticks out; before, the text made it taller. Such a box stays whole at the end of a page, as with `h-*`, so text that sticks out past the page does not continue on the next one. `min-h-fit` and `max-h-fit` stand for the height from the ratio instead of the height of the content, and a width in percent counts `min-h-*` and `max-h-*` through the ratio while the box around it takes its width from its content. In a `flex-col flex-wrap` box, the height follows from the width that the content needs, and the box is stretched only afterwards, so it can be wider than its ratio. Documents with such boxes look different, all others keep their output. [#526](https://github.com/RentnerKev/RentnerPDF/pull/526)
- Pictures (`<Image>`, `<Svg>`) with a fixed height no longer make the columns around them too wide. Three `flex-1` columns with a picture of `w-full h-[170px]` are now equally wide, like without the height; before, each column was at least as wide as the picture in its natural ratio, and the row stuck out of the page. The same applies to grid tracks, table columns and `w-min` boxes around such pictures, and `w-min` pictures have their natural size instead of none. `min-w-fit` keeps the old width, and so does `max-w-none` on a picture without a width in percent. [#498](https://github.com/RentnerKev/RentnerPDF/issues/498)
- A `grid` with `w-max` or `w-min` applies its `min-w-*` and `max-w-*` before its columns fill it, as in browsers and as `w-fit` already did. The columns of `grid w-max max-w-[80pt]` now fit into the 80 pt and their texts wrap; before, they stuck out of the grid, or the grid was too low and what follows covered its text. Documents with such grids look different; those without a grid that has a minimum or maximum size keep their output. [#527](https://github.com/RentnerKev/RentnerPDF/pull/527)
- `items-baseline` and `self-baseline` align the first lines of text in rows of `flex` and `grid` boxes, for texts of any size, line height and font, and for boxes with padding, borders and other boxes in them. Before, they aligned the bottom edges, so a small text next to a large one stood too low. Rows with these classes look different, all others keep their output. [#502](https://github.com/RentnerKev/RentnerPDF/issues/502)
- `border-collapse` on a `<Table>` draws one line between two cells instead of the borders of both, with the rules of CSS for borders of several widths, styles, rows and the table. It works in element and data tables with `colSpan`, `rowSpan` and right-to-left text. At page breaks, the last row, repeated headers and footers and running totals have complete lines. Before, the class did nothing and gave a warning, which it still does on other components. Tables without the class keep their output. [#495](https://github.com/RentnerKev/RentnerPDF/issues/495)
- `text-pretty` text that fits on one line stays on one line, however many places to break it has. On a very wide line, for example in a box as wide as a long `truncate` text next to it, hyphenated text of about 60 words was split into two lines, and the second line stuck out of its box. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)

### Error messages

- The first render explains a wrong setup instead of failing with an internal `TypeError`. A React element passed to `render()` or another method of the engine, which happens without `jsxImportSource` or with the components of `@rentnerkev/pdf/react`, fails with `INVALID_DOCUMENT` and a message that names both fixes. A component instead of an element, a promise, `undefined` and other values name what was found and what is expected ([guide](docs/usage.md#setup-mistakes)). [#487](https://github.com/RentnerKev/RentnerPDF/issues/487)
- A wrong value in a document says what is expected in words: `invalid value "A9", expected one of "A0", "A1", …` for a page size, and `expected a number of points or a CSS length such as "10mm"` instead of the name of an internal type. [#487](https://github.com/RentnerKev/RentnerPDF/issues/487)
- Text with a font family that is not registered gives an `UNREGISTERED_FONT` warning, once per family. It names the family, the font used instead and the registered families, with a `suggestion` for a misspelled name. It covers classes, `style`, theme tokens and SVG text, also `font-serif` and `font-mono` without a font of their own, and stays a warning with `strict`. The PDFs stay the same ([guide](docs/usage.md#fonts-and-fallback)). [#501](https://github.com/RentnerKev/RentnerPDF/issues/501)
- A property that a component does not know gives an `UNKNOWN_PROPERTY` warning with the component, its path and, with the development JSX runtime, the source file and line. A close match is the `suggestion`, such as `lang` for `language` and `className` for `clasName` and `class`. For an event handler such as `onClick`, the message says that a PDF has no events. It works for both runtimes and the factories, stays a warning with `strict`, and the PDFs stay the same ([guide](docs/usage.md#warnings)). [#494](https://github.com/RentnerKev/RentnerPDF/issues/494)
- During development, `render()`, `renderSync()`, `renderToStream()`, `renderToPdf()` and the previews write each warning once per engine to the console, with its path and, if known, its source file and line. Before, a misspelled class was only visible with `renderDetailed()`. Nothing is logged unless `NODE_ENV` is `development`. `onWarning` of `createEngine()`, `createWorkerEngine()` and every render receives the warnings instead, also in production ([guide](docs/usage.md#warnings-in-the-console-and-onwarning)). [#488](https://github.com/RentnerKev/RentnerPDF/issues/488)

### Behavior changes

Existing documents and apps can behave differently:

- **Removed import paths:** `@rentnerkev/pdf/worker` and `@rentnerkev/pdf/tailwind-merge` are gone. Both only repeated exports of `@rentnerkev/pdf`, so change the import path: `import { createWorkerEngine, serveRenderWorker } from '@rentnerkev/pdf'` and `import { rentnerPdfMergeConfig, isLineCount } from '@rentnerkev/pdf'`, also for their types. The functions, the types and the size of browser bundles stay the same. The guide had promised these paths for all of 1.x; this release makes an exception, so that every function has one import path. An old import fails with `ERR_PACKAGE_PATH_NOT_EXPORTED` or the message of your bundler. [#539](https://github.com/RentnerKev/RentnerPDF/pull/539)
- **Old WebAssembly files:** the engine no longer loads files of `dist/wasm/pkg/` from a version before v1.2.0. This only concerns apps that copied them and did not copy them again after an update. The error names the version of the files and says what to copy ([guide](docs/usage.md#copy-the-engine-files)). [#539](https://github.com/RentnerKev/RentnerPDF/pull/539)
- **Classes that were ignored:** the classes of the section Styling gave an `UNSUPPORTED_CLASS` or `NO_EFFECT` warning, or an error with `strict`, or had no effect, and now render. Documents that already use them look different. Documents without them keep their output, apart from the version in the producer entry and the changes below. [#463](https://github.com/RentnerKev/RentnerPDF/pull/463) · [#465](https://github.com/RentnerKev/RentnerPDF/pull/465) · [#478](https://github.com/RentnerKev/RentnerPDF/pull/478) · [#479](https://github.com/RentnerKev/RentnerPDF/pull/479) · [#480](https://github.com/RentnerKev/RentnerPDF/pull/480) · [#484](https://github.com/RentnerKev/RentnerPDF/pull/484) · [#485](https://github.com/RentnerKev/RentnerPDF/pull/485)
- **Transparency in PDF/A-1:** opacity below 100 %, transparent colors of gradients and soft or transparent shadows fail there with `STANDARD_VIOLATION`, because PDF/A-1 forbids transparency. The same classes were ignored before. PDF/A-2 and later allow them. [#463](https://github.com/RentnerKev/RentnerPDF/pull/463) · [#465](https://github.com/RentnerKev/RentnerPDF/pull/465) · [#479](https://github.com/RentnerKev/RentnerPDF/pull/479)
- **Borders with missing sides:** boxes with double lines or rounded corners that have no border on one side, such as `border-b-4 border-double`, no longer show a hairline there in the PDF viewer. Their bytes change. [#484](https://github.com/RentnerKev/RentnerPDF/pull/484)
- **`onError` of `<PdfPreview document>`:** it now gets the error of a failed render. Before, it was passed on to the `<iframe>` as a DOM event handler, where it never told about a render. [#536](https://github.com/RentnerKev/RentnerPDF/pull/536)
- **Several files of one font:** if registered files have the same family, weight, width and style, characters that the first one lacks now come from the other files instead of the default family or another fallback font. A line that ends at a soft hyphen now shows a hyphen of the next font if its own font has none, as files for Cyrillic only. [#500](https://github.com/RentnerKev/RentnerPDF/issues/500)
- **Layout as in browsers:** pages can look different where a picture has a fixed height, a grid item or a child of a `flex-col` box with margins is as wide as its content, a box has an `aspect-*` class together with a minimum or maximum size or in a `flex-col flex-wrap` box, a `grid` has `w-max` or `w-min` together with a minimum or maximum width, or a row uses `items-baseline` or `self-baseline`. The section Layout above describes each case.
- **Requests of the viewer:** `PdfViewer` requests its PDF and the script of its worker during its first render, together with the engine, and no longer in an effect. If the file is invoice XML, it stops the worker. A `{ document }` source loads one more chunk of your bundle. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)
- **Printed invoices:** the pages of PDFs with the experimental invoice components change. `<InvoiceTotals>` leaves out the total excluding VAT without allowances, the total VAT with one VAT rate and the total including VAT, which `allRows` brings back. `<InvoiceParty>` shows the country only if the seller and the buyer are in different countries. The cells of `<InvoiceLines>` and `<InvoiceTotals>` have the class `px-1` unless `cellClassName` replaces it. `renderXmlInvoice()` keeps every value and writes names beside the codes of units and countries, such as "3 hours (HUR)" and "Germany (DE)". [#506](https://github.com/RentnerKev/RentnerPDF/pull/506)
- **Types of invoices:** in the experimental input types, `quantity`, `unitPrice`, `rate` and `amount` are now `string | number` and the `tax` of a line or an allowance is optional. `Invoice`, the result of `createInvoice()`, keeps decimal strings and the VAT of every line. Allowances of the input have the type `InvoiceAllowanceInput`. [#509](https://github.com/RentnerKev/RentnerPDF/pull/509)
- **Wrong invoices fail earlier:** the experimental `createInvoice()` rejects a `unitCode` that is not on the list of EN 16931, such as `STD`, which failed only when the XML was written, and an IBAN with a wrong length for its country or wrong check digits, such as `DE00120300000000202051`, which never failed. The messages of `INVOICE_INVALID` have a new wording, name the rule and can have several lines; the path and `details.rule` of the first mistake stay. [#513](https://github.com/RentnerKev/RentnerPDF/pull/513)
- **Messages of `INVALID_DOCUMENT`:** wrong values have a new wording, so compare `error.code` and `error.path` instead of the message. The `path` of a `null` for an optional field always names the field, also when it is the last one of its object. An IR document whose `pages` are no array fails; it gave a PDF without pages before. [#487](https://github.com/RentnerKev/RentnerPDF/issues/487)

### Performance measurements

v1.3.3 and v1.4.0 ran on the same GitHub Actions runner for each scenario group, the batch of 10,000 invoices and the HTTP server in eight rounds in which the releases took turns at running first. All 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.3.3 run, so v1.3.3 keeps its published figures. Documents without the new features stay close to v1.3.3. On that basis, throughput for 10,000 invoices was 1,858.2 against 1,846.5 documents per second with a peak of 127.4 against 126.4 MiB, and the HTTP invoice server handled 3,861.5 against 3,839.4 PDFs per second with the same p99 timer drift of 0.93 ms. In single rounds, the server was between 1.9 % slower and 3.1 % faster, so that gain is not certain. An invoice took about 1 % less CPU time in the batch and 3 to 4 % less on the server, on Node.js and Bun. The native Node.js warm median was 248.6 against 250.0 ms for the 500-page statement and 31.4 against 30.7 ms for 100 pages of text. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)

The engine checks once per document or per box whether it needs the new features. In WebAssembly, an invoice takes 6 % fewer operations than in v1.3.3, and a table with 10,000 rows and the 500-page statement take 1.5 % fewer. One case is slower: a page with twenty SVG charts takes 0.02 to 0.04 ms longer on the native engine, about 4 to 5 %. The engines are larger, 11.1 instead of 10.4 MB for Windows x64 and 6.1 instead of 5.7 MB for WebAssembly before compression. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)

E-invoices are measured once per release, without rounds. Their rate was between 4 % lower and 1 % higher than with v1.3.3, for example 447.9 against 451.1 per second for one native render at a time on Node.js and 1,017.5 against 1,007.7 for four. The two largest differences are those of four WebAssembly workers. Single figures vary by as much between runs, but a small slowdown cannot be ruled out. The [S8 e-invoice table](docs/benchmarks.md#s8-e-invoices) lists every case. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)

The viewer shows the first page of a long PDF sooner than v1.3.3. Both ran in turns in the same browser, and the figures are projected onto the published v1.3.3 run as well, whose figures the other viewers keep. Over a simulated connection with 10 Mbit/s and 50 ms per request, the 100-page report took a median of 660 instead of 750 ms and the 500-page statement 750 instead of 810 ms, each faster in all twelve rounds, and the one-page invoice 613 against 621 ms. PDF.js needed 858, 1,002 and 671 ms, and React-PDF 974, 1,117 and 787 ms. The viewer built into Chromium has no code to download and was faster for the report and the invoice with 456 and 287 ms, but needed 1,552 ms for the statement. On a second visit, the statement appeared after 394 instead of 449 ms. Over localhost, where downloads take no time, the invoice, the report and the statement took 152, 173 and 192 ms, against 154, 183 and 194 ms for v1.3.3 and 183, 183 and 204 ms for PDF.js. Only the gain of the report is clear, in ten of twelve rounds. A report by pdfmake took 181 instead of 200 ms there and shows no clear change over the slow connection. Drawing a page takes as long as in v1.3.3: 4.6 to 7.3 ms at 100%, against 6.7 to 11.2 ms for PDF.js. At 200%, PDF.js was faster for the report and the statement. The live preview with the engine in a Web Worker shows an edit of the two-page invoice after a median of 14.3 against 14.6 ms, and opens about 2 to 3 % later, such as after 351 against 340 ms for the report. The [viewer comparison](docs/benchmarks.md#pdf-viewers) lists every document, and the [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps. [#529](https://github.com/RentnerKev/RentnerPDF/pull/529)

## v1.3.3

[v1.3.2...v1.3.3](https://github.com/RentnerKev/RentnerPDF/compare/v1.3.2...v1.3.3)

### Highlights

- **Show the first page sooner.** Over a real connection, downloads decide when the first page appears. `rentnerpdf_viewer.wasm` is now about 340 instead of 560 KB with Brotli: the decoders for JPEG 2000 and JBIG2 images, the decryption of protected PDFs and the writer for saved changes load only when a PDF needs them. The viewer requests the engine with its first render, and of a large PDF it first requests only what the first page needs. At 10 Mbit/s, the first page appears 0.2 to 0.4 seconds sooner. `preloadPdfViewer()` starts the worker, the engine and the PDF before the code of the viewer is there, for example in the loader of a route. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442) · [#445](https://github.com/RentnerKev/RentnerPDF/pull/445) · [#446](https://github.com/RentnerKev/RentnerPDF/pull/446) · [#447](https://github.com/RentnerKev/RentnerPDF/pull/447)
- **Draw pages faster.** The engine keeps the shapes of the glyphs it has drawn for the next pages of a document and composites text by rows, so pages with text take 16 to 21 % less time. The pixels stay the same. [#448](https://github.com/RentnerKev/RentnerPDF/pull/448)
- **Use the viewer in German.** `language={viewerGerman}` switches every text, tooltip, accessible name and message of `PdfViewer`, its invoice tab and the live preview to German, with amounts such as `1.234,56 €`. Every text has a typed key, so you can replace single ones or add a language, and an app in English does not bundle the German texts. [#436](https://github.com/RentnerKev/RentnerPDF/pull/436)
- **Write e-invoices without blocking the server.** The native engine validates the XML of generated invoices on its render threads instead of the JavaScript thread, and the validation takes about a third of the CPU time. Every rule still runs, and batches scale with parallel renders again. [#435](https://github.com/RentnerKev/RentnerPDF/pull/435) · [#440](https://github.com/RentnerKev/RentnerPDF/pull/440)
- **Validate with the current rules.** `validateXmlInvoice()` checks every invoice except an XRechnung with the CEN validation artefacts 1.3.17 and the code lists of 2026-11-15, and accepts the elements that ZUGFeRD 2.6 (Factur-X 1.10) adds to BASIC and EXTENDED. XRechnung keeps the rules of its latest configuration, 3.0.2. The validation is a technical check, not a legal or tax assessment. [#433](https://github.com/RentnerKev/RentnerPDF/pull/433)
- **Save the files embedded in an e-invoice.** The invoice tab offers a download for each file that a supporting document embeds, such as a time sheet. The viewer cleans its name, limits its type to those of EN 16931 and never opens it. [#432](https://github.com/RentnerKev/RentnerPDF/pull/432)
- **Use more of Tailwind.** `aspect-*`, `outline-*`, `indent-*`, limits from the content such as `max-w-fit`, and page breaks to a left or right page now work in the native and WebAssembly engines, the viewer and the live preview. [#437](https://github.com/RentnerKev/RentnerPDF/pull/437)

### Viewer

- `preloadPdfViewer(url?, { assetBaseUrl, rangeRequests, signal }?)` comes from `@rentnerkev/pdf/viewer` and `@rentnerkev/pdf/viewer/core`. `PdfViewer` and `openPdf()` take over what has arrived, and a call that fails changes nothing, because the viewer loads again what is missing. One worker and the start of one PDF wait for up to 30 seconds. Abort `signal` when the user signs out, so that the next viewer sends its own request. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442)
- Of a large PDF, the viewer requests parts of 64 instead of 256 KB until its first page is up. It reads the page tree itself and requests everything that the page refers to at once, instead of one object after the other. [#445](https://github.com/RentnerKev/RentnerPDF/pull/445)
- The engine of the viewer is built for its size, and still opens a PDF with 500 pages about as fast as the larger one of v1.3.2. [#448](https://github.com/RentnerKev/RentnerPDF/pull/448) · [#454](https://github.com/RentnerKev/RentnerPDF/pull/454)
- `@rentnerkev/pdf/viewer/wasm-binary` is the engine that the viewer loads, so a page can name its URL in `<link rel="preload">` ([guide](docs/usage.md#load-the-viewer-ahead)). Aborting `openPdf()` while the engine loads rejects at once. [#446](https://github.com/RentnerKev/RentnerPDF/pull/446)
- The writer loads once a page has form fields that can be filled in or gets its first highlight or comment, and the page keeps it for saving. A page whose JPEG 2000 or JBIG2 images need a decoder that cannot load fails with `INCOMPLETE_RENDER` instead of looking like an empty scan. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442)
- `PdfViewer`, `PdfViewerProvider` and the live preview take `language`, which can change while a document is open. **Download PDF** of an invoice XML file writes a German PDF in a German viewer. Findings of the validation, errors in `onError` and the JSON report stay English. [#436](https://github.com/RentnerKev/RentnerPDF/pull/436) · [#440](https://github.com/RentnerKev/RentnerPDF/pull/440)
- The icon buttons draw their icons instead of showing characters such as `‹` and `−`, which sit where the font puts them, so the icons are in the middle of their buttons, also with `unstyled`. [#452](https://github.com/RentnerKev/RentnerPDF/pull/452)
- The selects for the page layout and the theme have a menu of their own that an application can style with `classNames` for `select`, `selectMenu` and `selectOption` ([guide](docs/usage.md#icons-and-selects-of-the-toolbar)). It takes the mouse and the keyboard, and neither the viewer nor its toolbar cuts it off. [#452](https://github.com/RentnerKev/RentnerPDF/pull/452)
- PDFs that only have an owner password, for example to restrict changes, open without asking for it in `PdfViewer`, `openPdf()` and the Rust API. Like every encrypted PDF, they cannot be filled in, commented on or exported by page. [#450](https://github.com/RentnerKev/RentnerPDF/pull/450)
- In Chromium, with HTTPS or on localhost, the worker hands visible pages over as bitmaps, so `PdfViewer` has a page at 200 % on its canvas about 1 ms sooner. `renderPage()` returns the same pixels as before and does not get faster. [#451](https://github.com/RentnerKev/RentnerPDF/pull/451)
- Cancelling a page, a search or a thumbnail no longer restarts the worker of the viewer if the work ends within 25 ms, and a visible page waits just as briefly for work in the background. On a laptop with Chromium, a page of a PDF with 500 pages that was needed during a search came after a median of 4 instead of 34 ms, and a search during which pages were needed all the time took 0.8 instead of 1.5 seconds. Where pages take longer to draw, for example with many images, the worker stops at once as before. [#458](https://github.com/RentnerKev/RentnerPDF/pull/458)
- PDFs with damaged streams open where the search for their end alone used up the limit before. Text of embedded TrueType fonts without a character map comes from the glyph names or the Unicode table of the font, so it can be searched and copied, and character maps that build on another stream are read. [#434](https://github.com/RentnerKev/RentnerPDF/pull/434)

### API

- `viewerGerman` and the type `PdfViewerLanguage` come from the viewer and React entries. [#436](https://github.com/RentnerKev/RentnerPDF/pull/436)
- `XmlInvoiceUnchecked['code']` has the new value `'newer-elements'` for elements of newer CII versions whose content is not checked, and `PdfViewerPart` has `'downloadInvoiceAttachmentButton'`, `'select'`, `'selectMenu'` and `'selectOption'`. Code that handles every value of these unions needs a new case. [#432](https://github.com/RentnerKev/RentnerPDF/pull/432) · [#433](https://github.com/RentnerKev/RentnerPDF/pull/433) · [#452](https://github.com/RentnerKev/RentnerPDF/pull/452)

### Behavior changes

Existing documents, invoices and apps can behave differently:

- **Assets:** apps that copy the files for `assetBaseUrl` one by one also need `rentnerpdf_viewer_images.wasm`, `rentnerpdf_viewer_security.wasm` and `rentnerpdf_viewer_writer.wasm`. Bundlers and apps that copy the whole `dist/wasm/pkg/` folder need no change. Keep the files available, and the token of a signed `assetBaseUrl` valid, for as long as a viewer can be open. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442) · [#447](https://github.com/RentnerKev/RentnerPDF/pull/447)
- **Requests of the viewer:** `PdfViewer` requests the engine during its first render for every URL that does not end in `.xml`, no longer only once the response shows a PDF. If the file is invoice XML, it cancels the request. [#446](https://github.com/RentnerKev/RentnerPDF/pull/446)
- **Selects of the toolbar:** the page layout and theme selects are buttons with a menu, no longer `<select>` elements. Browser tests that use `selectOption()` on them need a click on the button and on the option; their role `combobox` and their names stay the same. With `unstyled`, style `[data-active]` of the options, which shows where the keyboard is. [#452](https://github.com/RentnerKev/RentnerPDF/pull/452)
- **Encrypted PDFs:** a PDF whose encryption is damaged or not supported fails at once instead of asking for a password that cannot help. The viewer does not apply the restrictions on printing and copying that an owner password sets, also not for the files that now open without one. [#450](https://github.com/RentnerKev/RentnerPDF/pull/450)
- **Limits from the content:** `min-w-*`, `max-w-*`, `min-h-*` and `max-h-*` with `min`, `max` or `fit` behaved as `auto` or `none` and now limit the box. A box with such a maximum height can break across pages instead of staying on one. [#437](https://github.com/RentnerKev/RentnerPDF/pull/437)
- **Left and right pages:** `break-before-left|right` and `break-after-left|right`, as classes or in `style`, were plain page breaks. They can now add a blank page, which shifts later page numbers and raises the total, and they also apply between two `<Page>` templates. [#437](https://github.com/RentnerKev/RentnerPDF/pull/437)
- **Classes that were ignored:** `aspect-*`, `outline-*` and `indent-*` gave an `UNSUPPORTED_CLASS` warning, or an error with `strict`, and now render. Documents without these classes keep their output, apart from the version in the producer entry. [#437](https://github.com/RentnerKev/RentnerPDF/pull/437)
- **Codes of e-invoices:** outside of XRechnung, the currency `STD`, the address schemes `0219` and `0220` and, in CII, the country `AN` are withdrawn and now errors. New are the currency `STN`, the address scheme `9960`, the identifier schemes `0249` to `0251`, 18 VAT exemption reasons for Spain, the country `SS` in CII and 18 note subject codes in UBL. [#433](https://github.com/RentnerKev/RentnerPDF/pull/433)
- **Rules of e-invoices:** outside of XRechnung, a VAT identifier in UBL has to start with a country code or `EL`, header attachments in CII need a type and a file name, and some elements of parties, payment and delivery are required or allowed only once. The rules BR-AF and BR-AG are now called BR-IG and BR-IP. The [usage guide](docs/usage.md#e-invoice-support) lists the rules of each profile. [#433](https://github.com/RentnerKev/RentnerPDF/pull/433)
- **Order of rendering:** on the native engine, asynchronous outputs of an e-invoice run the components of the document after the validation, no longer in the same tick as the call. While all `threads` render, one more thread can validate. [#435](https://github.com/RentnerKev/RentnerPDF/pull/435) · [#440](https://github.com/RentnerKev/RentnerPDF/pull/440)

### Fixes and compatibility

- PDFs with many or large images and large tables take less time. The writer no longer copies the data of an image twice, and the native engine keeps up to 16 MiB of memory between renders instead of requesting it from the operating system again. It frees what 256 renders in a row did not need, and `close()` frees everything. With several renders at a time, the peak memory can be up to 24 MB higher, and after a table of about 7,500 to 14,600 rows, up to 25 MB more can stay in the process. [#457](https://github.com/RentnerKev/RentnerPDF/pull/457)
- Nested columns, rows and grids keep more of their measurements, so deep layouts do not measure the same content again and again. Ordinary documents keep their layout. [#437](https://github.com/RentnerKev/RentnerPDF/pull/437) · [#441](https://github.com/RentnerKev/RentnerPDF/pull/441)
- In Bun, an asynchronous render on an engine that belongs to another copy of the addon is refused with `InvalidArg`. A setter for `code` on `Object.prototype` no longer runs when the addon creates an error. [#438](https://github.com/RentnerKev/RentnerPDF/pull/438)

### Build and verification

- The worker pool no longer contains unsafe code, and the bindings to Node.js and WebAssembly have 38 `unsafe` blocks instead of 91. Clippy requires a safety comment for each of them, also in the WebAssembly and Windows code. [#438](https://github.com/RentnerKev/RentnerPDF/pull/438)
- The npm release starts only after CI, Rendering and Standards passed for the exact release commit. [#431](https://github.com/RentnerKev/RentnerPDF/pull/431)
- The Standards workflow compares the validation with KoSIT Validator 1.6.3 on 497 invoices: 136 with the XRechnung 3.0.2 configuration and 361 with the CEN artefacts 1.3.17. Both agree except for the [documented differences](docs/usage.md#validate-invoice-xml). [#433](https://github.com/RentnerKev/RentnerPDF/pull/433)
- `test:viewer` compares every export and import of the viewer modules, and each module has a size budget of its own. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442)
- The viewer benchmark also measures over a connection with 50 ms per request and 10 Mbit/s, on a second visit and with preload hints, how fast RentnerPDF and PDF.js draw, and a PDF written by pdfmake. It can run an earlier build in turns with the current one. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442) · [#449](https://github.com/RentnerKev/RentnerPDF/pull/449)
- The benchmark workflow warms its runner up first, and measures the batch of 10,000 invoices and the HTTP server in eight rounds in which v1.3.2 and v1.3.3 take turns at running first. Before, a background process of the runner could make a release look slower. [#453](https://github.com/RentnerKev/RentnerPDF/pull/453)

### Performance measurements

v1.3.2 and v1.3.3 ran on the same GitHub Actions runner for each scenario group, the batch of 10,000 invoices and the HTTP server in eight rounds in which the releases took turns at running first. All 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.3.2 run, so v1.3.2 keeps its published figures. Generation of plain documents stays close to v1.3.2. On that basis, throughput for 10,000 invoices was 1,846.5 against 1,863.3 documents per second, and the HTTP invoice server handled 3,839.4 against 3,895.1 PDFs per second. Its p99 timer drift was 0.93 against 0.91 ms, but between 7 % lower and 6 % higher in the single rounds, so it shows no clear difference. In both, a plain invoice took about 1 % more CPU time. The native Node.js warm median was 250.0 against 252.1 ms for the 500-page statement and 30.7 against 30.3 ms for 100 pages of text. [#444](https://github.com/RentnerKev/RentnerPDF/pull/444) · [#453](https://github.com/RentnerKev/RentnerPDF/pull/453)

PDFs with many images and large tables are faster on the native engine. On Bun, it wrote 827.1 instead of 668.1 documents per second for the catalog with 70 images, and on Node.js 712.6 instead of 634.4. The table with 10,000 rows took 95.3 instead of 106.7 ms on Bun and 99.7 instead of 111.9 ms on Node.js. [#457](https://github.com/RentnerKev/RentnerPDF/pull/457) · [#444](https://github.com/RentnerKev/RentnerPDF/pull/444)

E-invoices are faster, because the validation of their XML needs less work and runs on the render threads. On native Node.js, one render at a time wrote 585.7 instead of 414.6 e-invoices per second, and four parallel renders in one process 1,263.0 instead of 604.4, so they now more than double the throughput of one. Four WebAssembly workers reached 974.9 instead of 721.8. An e-invoice still took 0.94 ms more CPU than a plain invoice of the same batch, against 1.63 ms before. The [S8 e-invoice table](docs/benchmarks.md#s8-e-invoices) lists both engines and runtimes. [#435](https://github.com/RentnerKev/RentnerPDF/pull/435) · [#444](https://github.com/RentnerKev/RentnerPDF/pull/444)

Over a simulated connection with 10 Mbit/s and 50 ms per request, the viewer showed the first page of the one-page invoice after a median of 621 instead of 825 ms, of the 100-page report after 750 instead of 1,044 ms and of the 500-page statement after 810 instead of 1,240 ms. PDF.js needed 671, 858 and 1,002 ms, and React-PDF 787, 974 and 1,117 ms. The viewer built into Chromium has no code to download and was faster for the first two with 287 and 456 ms, but needed 1,552 ms for the statement. On a second visit, the statement appeared after 449 instead of 658 ms, and the invoice after 189 against 181 ms. Over localhost, where downloads take no time, v1.3.3 is close to v1.3.2: the three PDFs took 154, 183 and 194 ms, against 165, 178 and 197 ms. PDF.js needed 183, 183 and 204 ms there. Differences of a few milliseconds change between runs. [#442](https://github.com/RentnerKev/RentnerPDF/pull/442) · [#445](https://github.com/RentnerKev/RentnerPDF/pull/445) · [#446](https://github.com/RentnerKev/RentnerPDF/pull/446) · [#447](https://github.com/RentnerKev/RentnerPDF/pull/447) · [#448](https://github.com/RentnerKev/RentnerPDF/pull/448) · [#449](https://github.com/RentnerKev/RentnerPDF/pull/449) · [#454](https://github.com/RentnerKev/RentnerPDF/pull/454)

Drawing a page at 100% took 4.5 to 7.4 ms, against 5.4 to 8.8 ms for v1.3.2 and 6.7 to 11.2 ms for PDF.js. At 200%, the size for a sharp display, it took 10.5 to 13.8 instead of 12.5 to 17.4 ms. PDF.js was faster there for the report and the statement with 9.7 against 10.8 and 9.1 against 10.5 ms, and slower for the report by pdfmake with 14.2 against 13.8 ms. The [viewer comparison](docs/benchmarks.md#pdf-viewers) lists every document. The live preview shows an edit about as fast as v1.3.2: after a median of 15.0 against 16.5 ms for the two-page invoice with the engine in a Web Worker, and after 56.9 against 57.0 ms for the report. The [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps, and `benchmarks/references/viewer.json` holds every viewer sample. [#448](https://github.com/RentnerKev/RentnerPDF/pull/448) · [#449](https://github.com/RentnerKev/RentnerPDF/pull/449) · [#444](https://github.com/RentnerKev/RentnerPDF/pull/444)

## v1.3.2

[v1.3.1...v1.3.2](https://github.com/RentnerKev/RentnerPDF/compare/v1.3.1...v1.3.2)

### Highlights

- **See the whole e-invoice in the viewer.** With `toolbar={{ invoice: true }}`, the invoice tab of `PdfViewer` shows every value of an embedded Factur-X, ZUGFeRD or XRechnung invoice: parties, delivery, references, line items, allowances and charges, VAT breakdown, totals, payment and notes. Each value has the text of the XML as its tooltip, and **Show original values** shows the XML as written. The Rust core reads CII and UBL into one model, and browsers load it as the separate `rentnerpdf_invoice.wasm` module when the tab opens. [#380](https://github.com/RentnerKev/RentnerPDF/pull/380) · [#389](https://github.com/RentnerKev/RentnerPDF/pull/389) · [#390](https://github.com/RentnerKev/RentnerPDF/pull/390)
- **Open invoice XML without a PDF.** `PdfViewer` takes an XRechnung or other invoice XML file as its `source` and tells it from a PDF by its first bytes. It shows the invoice, loads only the invoice module and offers **Download XML** and **Download PDF**: a PDF for reading and printing that names the XML file and its SHA-256 hash as the original invoice. [#394](https://github.com/RentnerKev/RentnerPDF/pull/394) · [#397](https://github.com/RentnerKev/RentnerPDF/pull/397)
- **Compare the pages with the XML.** The invoice tab looks for the invoice number, dates, parties, VAT IDs, IBANs, totals and VAT breakdown in the text of the pages and reports each as matching, different, not found or not comparable. Found values are highlighted on the pages. The comparison is a heuristic and does not replace a validation. [#395](https://github.com/RentnerKev/RentnerPDF/pull/395)
- **Validate e-invoices.** `validateXmlInvoice()` (experimental) checks CII and UBL invoices against the schema structure, the syntax bindings, the business rules and the code lists of EN 16931, and XRechnung 3.0.2 invoices also against the rules of the XRechnung configuration. The invoice tab shows the verdict and every finding with its rule, business terms and position in the XML, and **Download report** saves them as JSON. CI checks 442 valid and invalid invoices with the KoSIT Validator, and both agree on the validity and the rule IDs of each. The validation is a technical check, not a legal or tax assessment. [#391](https://github.com/RentnerKev/RentnerPDF/pull/391) · [#396](https://github.com/RentnerKev/RentnerPDF/pull/396) · [#401](https://github.com/RentnerKev/RentnerPDF/pull/401) · [#403](https://github.com/RentnerKev/RentnerPDF/pull/403) · [#412](https://github.com/RentnerKev/RentnerPDF/pull/412)
- **Handle e-invoices on servers.** `getInvoiceFile()` returns the embedded invoice XML of an uploaded PDF, `readXmlInvoice()` and `validateXmlInvoice()` read and check it, `renderXmlInvoice()` renders invoice XML as a PDF, and `createXmlInvoiceReport()` builds the report of the viewer. All of them are experimental. Generated invoices are now checked with the full rules before they are written. [#379](https://github.com/RentnerKev/RentnerPDF/pull/379) · [#393](https://github.com/RentnerKev/RentnerPDF/pull/393) · [#399](https://github.com/RentnerKev/RentnerPDF/pull/399) · [#403](https://github.com/RentnerKev/RentnerPDF/pull/403)

### Viewer

- Pages of the viewer and the live preview take the size of their canvas in device pixels, so text no longer looks blurred, most visibly on displays at 100 %. `initialScale="page-width"` fits the first page to the width at any zoom up to 400 % and follows the width until the reader zooms. [#382](https://github.com/RentnerKev/RentnerPDF/pull/382)
- Text in one of the 14 standard PDF fonts that a PDF names without embedding, such as the Helvetica of PDFKit and React-PDF, is now drawn. The package ships PDFium's Foxit substitutes in `dist/fonts/`, about 260 KB, and the worker fetches only those a page needs. Symbol under names such as `SymbolMT` or `Symbol-Italic` takes the Symbol substitute, and a substitute that fails to load is not fetched again. Apps that copy `dist/fonts/` for `assetBaseUrl` get them without changes. [#386](https://github.com/RentnerKev/RentnerPDF/pull/386) · [#414](https://github.com/RentnerKev/RentnerPDF/pull/414)
- On a page whose Content Security Policy lacks `'wasm-unsafe-eval'`, the viewer reads and validates invoice XML in its worker. Firefox now opens PDFs and `{ document }` sources on such a page instead of stopping with "Cannot read PDF viewer reply". [#389](https://github.com/RentnerKev/RentnerPDF/pull/389) · [#398](https://github.com/RentnerKev/RentnerPDF/pull/398) · [#401](https://github.com/RentnerKev/RentnerPDF/pull/401)
- The comparison of the pages with the XML reads amounts whose thousands are grouped with a space or an apostrophe, such as `1 234,56` or `1'234.56`, and checks every date in the cell of a due-date label, so a due date after Skonto terms matches. Only slash dates that read one way, such as `31/12/2026`, decide whether a page writes the day or the month first. [#395](https://github.com/RentnerKev/RentnerPDF/pull/395) · [#414](https://github.com/RentnerKev/RentnerPDF/pull/414)
- Custom `toolbarIcons` that are block-level, such as SVG icons under Tailwind's preflight, sit in the centre of the toolbar buttons. [#385](https://github.com/RentnerKev/RentnerPDF/pull/385)
- New `PdfViewerPart` names style the invoice view, the comparison, the validation and the **Download PDF** and **Download report** buttons. `PdfLivePreviewProps` lists `scale` and `onScaleChange`. [#382](https://github.com/RentnerKev/RentnerPDF/pull/382) · [#390](https://github.com/RentnerKev/RentnerPDF/pull/390) · [#395](https://github.com/RentnerKev/RentnerPDF/pull/395) · [#397](https://github.com/RentnerKev/RentnerPDF/pull/397) · [#401](https://github.com/RentnerKev/RentnerPDF/pull/401) · [#403](https://github.com/RentnerKev/RentnerPDF/pull/403)

### API

All new invoice functions are experimental.

- `readXmlInvoice()` reads CII (Factur-X, ZUGFeRD 2.x, XRechnung) and UBL 2.1 invoices and credit notes into one model in the groups of EN 16931. Each value keeps its original text, line, column and path. It runs in the native addon in Node.js and Bun, in `rentnerpdf_invoice.wasm` in browsers, and in the module that the `workerd` entry bundles for Cloudflare Workers; a WebAssembly instance that traps is replaced on the next call. The model of an invoice may take up to 16 bytes per byte of XML. Beyond that, for example with many empty invoice lines, reading and validation return `unreadable` with reason `limit` and the message "The model of the invoice is larger than N bytes". Every label of UTF-16, such as `unicode` or `ucs-2`, needs a byte order mark, and a UBL invoice with two tax totals in the same currency takes its VAT breakdown from the one with subtotals. [#380](https://github.com/RentnerKev/RentnerPDF/pull/380) · [#413](https://github.com/RentnerKev/RentnerPDF/pull/413) · [#414](https://github.com/RentnerKev/RentnerPDF/pull/414)
- `validateXmlInvoice()` returns the status, profile, syntax, checked rules, what it did not check and up to 1,000 findings, and a warning never hides an error. Findings beyond the limit leave the budget for paths to the findings that are kept. MINIMUM and BASIC WL are not validatable, and the parts of EXTENDED beyond EN 16931 stay unchecked. `createXmlInvoiceReport()` writes a result in the documented `rentnerpdf-invoice-validation` JSON format, which gives the same bytes for the same input. [#391](https://github.com/RentnerKev/RentnerPDF/pull/391) · [#396](https://github.com/RentnerKev/RentnerPDF/pull/396) · [#403](https://github.com/RentnerKev/RentnerPDF/pull/403) · [#412](https://github.com/RentnerKev/RentnerPDF/pull/412)
- Amounts are computed exactly with up to 100 significant digits. A longer number is a structure error (`XSD-VALUE`), and a calculation that needs more digits fails its rule. The BR-DEC rules count the decimals of the text as written, like the CEN Schematron, so trailing white space counts. The [usage guide](docs/usage.md#validate-invoice-xml) lists the remaining differences from KoSIT. [#412](https://github.com/RentnerKev/RentnerPDF/pull/412)
- `getInvoiceFile()` is available as a function, on `Engine` and on `WorkerEngine`. It returns the name and bytes of the embedded invoice XML, or `undefined` for a PDF without one, and `maxAssetBytes` and `maxLetterheadParseBytes` limit it. The Rust core adds `Engine::invoice_file` and the `invoice` module. [#379](https://github.com/RentnerKev/RentnerPDF/pull/379) · [#380](https://github.com/RentnerKev/RentnerPDF/pull/380)
- `renderXmlInvoice()` renders invoice XML as a PDF in English or German. The PDF names the XML file and its SHA-256 hash, embeds no XML and does not replace the original invoice. `InvoiceLines` and `InvoiceTotals` take `cellClassName`. [#393](https://github.com/RentnerKev/RentnerPDF/pull/393)
- `loadInvoiceValidation()` loads the full rules for generated invoices in browsers and rejects when the module cannot load. [#399](https://github.com/RentnerKev/RentnerPDF/pull/399)

### Behavior changes

Existing invoices and viewers can behave differently:

- `invoiceToXml()` and `eInvoice` on `Document` check the written XML with the full rules of `validateXmlInvoice()` after the basic rules of `validateInvoice()`. An invoice that breaks one of the full rules now fails with `INVOICE_INVALID`: `details.validation` is `'full'`, `details.rule` names the first broken rule and `details.findings` lists all findings as JSON. Warnings do not fail. In browsers, synchronous outputs apply the full rules once `loadInvoiceValidation()` has resolved, and asynchronous outputs that cannot load the module keep the basic rules. [#399](https://github.com/RentnerKev/RentnerPDF/pull/399)
- The invoice tab shows the full invoice, the comparison and the validation instead of the summary of 1.3.1, and leaves out fields that the invoice does not contain instead of showing "Not specified". [#390](https://github.com/RentnerKev/RentnerPDF/pull/390) · [#395](https://github.com/RentnerKev/RentnerPDF/pull/395) · [#401](https://github.com/RentnerKev/RentnerPDF/pull/401)
- `PdfViewer` shows a source whose first bytes are XML as an invoice, whatever its name or MIME type. Before, such a source failed as a PDF. [#394](https://github.com/RentnerKev/RentnerPDF/pull/394)
- Viewer pages can be up to one device pixel larger, and a turned page rotates from its corner. Scale 1 still means one PDF point per CSS pixel, and PDF output does not change. [#382](https://github.com/RentnerKev/RentnerPDF/pull/382)
- On a page that may not compile WebAssembly, each document's worker compiles its engine, because the page cannot hold the compiled module for the next worker. Chromium kept it there before. [#398](https://github.com/RentnerKev/RentnerPDF/pull/398)

### Fixes and compatibility

- A table with running totals and a repeated footer ends on the current page when its remaining rows and the footer fit. Before, it reserved room for the carried-forward row and could break early, so a `break-inside-avoid` box that fit the page spanned two pages. [#388](https://github.com/RentnerKev/RentnerPDF/pull/388)
- In a Vite client bundle, `renderXmlInvoice()` needs `rentnerPdf({ client: 'allow' })`, like `render()`. The viewer writes the PDF of an XML source in its worker, so it needs no such option. [#393](https://github.com/RentnerKev/RentnerPDF/pull/393) · [#397](https://github.com/RentnerKev/RentnerPDF/pull/397)
- The `workerd` entry exports `getInvoiceFile()`, `exportPages()` and `mergePdfs()` on an engine without fonts, so they work in Cloudflare Workers. Before, the root versions failed there, because their default engine reads the bundled Noto Sans files. [#414](https://github.com/RentnerKev/RentnerPDF/pull/414)

### Build and verification

- `rentnerpdf_invoice.wasm` ships in the package with its engine notices, is part of the repeatable builds and has a raw budget of 384 KiB in the browser check. The production-graph check covers it, so the locked Cargo graphs stay free of external crates. [#380](https://github.com/RentnerKev/RentnerPDF/pull/380) · [#391](https://github.com/RentnerKev/RentnerPDF/pull/391)
- The Standards workflow compares `validateXmlInvoice()` with KoSIT Validator 1.6.3 and its XRechnung 3.0.2 configuration, and checks the generated schema tables and code lists against their sources. [#391](https://github.com/RentnerKev/RentnerPDF/pull/391) · [#396](https://github.com/RentnerKev/RentnerPDF/pull/396)
- Browser tests open Factur-X PDFs and XRechnung files in Chromium and Firefox, also under a CSP without `'wasm-unsafe-eval'`, and check that XML sources load only the invoice module. The release checks run `exportPages()`, `mergePdfs()` and `onProgress` of the worker engine in both browsers and in the consumer smoke test of the native and WebAssembly packages. [#394](https://github.com/RentnerKev/RentnerPDF/pull/394) · [#398](https://github.com/RentnerKev/RentnerPDF/pull/398) · [#402](https://github.com/RentnerKev/RentnerPDF/pull/402)
- The [E-invoices](docs/usage.md#e-invoices) section of the usage guide lists what RentnerPDF writes, reads and validates, and the [invoice viewer recipe](docs/recipes/invoice-viewer.md) covers setup, assets and pages under a CSP. The Next.js and TanStack Start examples open a Factur-X PDF and an XRechnung file. [#409](https://github.com/RentnerKev/RentnerPDF/pull/409)
- The S8 benchmark also renders its 1,000-invoice batch as e-invoices and validates their XML with the measured build. [#410](https://github.com/RentnerKev/RentnerPDF/pull/410)
- The declarations are built with TypeScript 7.1. [#404](https://github.com/RentnerKev/RentnerPDF/pull/404) · [#415](https://github.com/RentnerKev/RentnerPDF/pull/415) · [#416](https://github.com/RentnerKev/RentnerPDF/pull/416)

### Performance measurements

v1.3.1 and v1.3.2 ran back to back on the same GitHub Actions runner for each scenario group, and all 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.3.1 run, so v1.3.1 keeps its published figures. This release has no performance work, and generation stays close to v1.3.1. On that basis, throughput for 10,000 invoices stayed at 1,863.3 against 1,871.1 documents per second, the HTTP invoice server handled 3,895.1 instead of 3,735.0 PDFs per second with 0.91 instead of 1.08 ms of p99 timer drift, and the native Node.js warm median went from 254.5 to 252.1 ms for the 500-page statement and from 29.8 to 30.3 ms for 100 pages of text. [#411](https://github.com/RentnerKev/RentnerPDF/pull/411)

E-invoices cost more, because v1.3.2 checks the XML of every invoice it writes with the full rules. On native Node.js, one render at a time wrote 229.1 instead of 446.1 e-invoices per second, and each took 2.97 instead of 0.73 ms more CPU than a plain invoice of the same batch. The check runs on the JavaScript thread, so four parallel renders in one process reached 328.6 instead of 931.5 e-invoices per second, while four WebAssembly workers reached 382.9 instead of 625.8. The [S8 e-invoice table](docs/benchmarks.md#s8-e-invoices) lists both engines and runtimes. [#399](https://github.com/RentnerKev/RentnerPDF/pull/399) · [#410](https://github.com/RentnerKev/RentnerPDF/pull/410) · [#411](https://github.com/RentnerKev/RentnerPDF/pull/411)

The live preview shows an edit of the two-page invoice after a median of 15.8 ms with the engine in a Web Worker, against 15.0 ms for v1.3.1 on the same runner, and after 69.5 ms through a server route that waits 50 ms and answers at 10 Mbit/s. In the [viewer comparison](README.md#pdf-viewers), RentnerPDF had the lowest median time to the first visible page for the one-page invoice (174 ms against 199 ms with PDF.js) and the 100-page report (184 against 194 ms); for the 500-page statement, PDF.js was slightly faster (210 against 212 ms). The [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps, and `benchmarks/references/viewer.json` holds every viewer sample. [#411](https://github.com/RentnerKev/RentnerPDF/pull/411)

## v1.3.1

[v1.3.0...v1.3.1](https://github.com/RentnerKev/RentnerPDF/compare/v1.3.0...v1.3.1)

### Highlights

- **Preview a document while it is edited.** With `input` and `render`, `PdfPreview` draws the pages of the engine's layout on a canvas instead of reloading a PDF in an iframe. A server can create them with `renderPreview()`, so the browser loads no WebAssembly, and lines and page breaks match the exported PDF. Page, scroll position, zoom and search stay in place, and `onElementClick` reports elements with an `id` or `data-*` attributes. [#326](https://github.com/RentnerKev/RentnerPDF/pull/326) · [#329](https://github.com/RentnerKev/RentnerPDF/pull/329)
- **Export and merge existing PDFs.** `exportPages()` writes selected pages in any order, turned in steps of 90 degrees, and `mergePdfs()` combines whole files or page ranges. Text stays selectable, links and bookmarks follow their pages, and form fields keep their values. The new Export tab of the viewer selects, reorders and turns pages and adds files from the device. [#338](https://github.com/RentnerKev/RentnerPDF/pull/338) · [#340](https://github.com/RentnerKev/RentnerPDF/pull/340) · [#341](https://github.com/RentnerKev/RentnerPDF/pull/341) · [#342](https://github.com/RentnerKev/RentnerPDF/pull/342)
- **Highlight text and add comments in the viewer.** A new Comments tab lists them, and printed or downloaded PDFs contain them as annotations that other PDF programs show. [#351](https://github.com/RentnerKev/RentnerPDF/pull/351)
- **Read embedded e-invoices.** With `toolbar={{ invoice: true }}`, a sidebar tab shows the number, type, date, seller, buyer, currency, totals and profile of an embedded Factur-X, ZUGFeRD or XRechnung CII invoice and downloads its XML byte for byte. The data stays in the browser. [#352](https://github.com/RentnerKev/RentnerPDF/pull/352)
- **End long text with an ellipsis.** `truncate`, `text-ellipsis` and `line-clamp-*` cut text with `…` as in the browser, also in table and data-table cells. [#347](https://github.com/RentnerKev/RentnerPDF/pull/347)

### Viewer

- `PdfViewer` takes `page`, `scale` and `searchQuery` with their change callbacks, so the app's own navigation and the toolbar of the viewer stay in step. [#346](https://github.com/RentnerKev/RentnerPDF/pull/346)
- Printed and downloaded forms shape values in Arabic, Devanagari and other complex scripts and break their lines. `formFonts` adds fonts for scripts that neither the PDF nor the bundled Noto Sans covers. The browser loads the shaping engine only when a value needs it. [#350](https://github.com/RentnerKev/RentnerPDF/pull/350)
- A `{ document }` source accepts `fonts`, `defaultFont` and `fontFallback`. [#326](https://github.com/RentnerKev/RentnerPDF/pull/326)
- `getPdfBlob()` of an opened PDF takes a page selection, other PDFs `before` and `after`, `formFonts` and `annotations`. `getInvoiceFile()` returns the name and bytes of the embedded invoice. [#340](https://github.com/RentnerKev/RentnerPDF/pull/340) · [#342](https://github.com/RentnerKev/RentnerPDF/pull/342) · [#350](https://github.com/RentnerKev/RentnerPDF/pull/350) · [#351](https://github.com/RentnerKev/RentnerPDF/pull/351) · [#352](https://github.com/RentnerKev/RentnerPDF/pull/352)

### API

- `exportPages()`, `mergePdfs()` and `renderPreview()` are available as functions, on `Engine` and on `WorkerEngine`. `@rentnerkev/pdf/react` adds `renderToPreview()`. The Rust core adds `Engine::export_pages` and `Engine::merge_pdfs`, and the new error codes are `INVALID_PAGE_SELECTION` and `UNSUPPORTED_PDF`. [#326](https://github.com/RentnerKev/RentnerPDF/pull/326) · [#338](https://github.com/RentnerKev/RentnerPDF/pull/338) · [#341](https://github.com/RentnerKev/RentnerPDF/pull/341)
- `onProgress` (experimental) reports the stage, the page and an estimated fraction of a render in `render`, `renderDetailed`, `renderPreview`, `renderToStream`, the React render functions and the worker engine. `renderMany` reports one batch, and `usePdf` keeps the latest update in `state.progress`. [#364](https://github.com/RentnerKev/RentnerPDF/pull/364)
- The live preview is experimental, like `PdfPreview`. Elements gain an optional `dataset`, which never reaches the PDF. All IR changes are additive, and the worker protocol stays `rentnerpdf-worker/1` with new requests. [#326](https://github.com/RentnerKev/RentnerPDF/pull/326) · [#341](https://github.com/RentnerKev/RentnerPDF/pull/341) · [#364](https://github.com/RentnerKev/RentnerPDF/pull/364)

### Behavior changes

Existing documents and viewers can look different:

- `truncate` and `text-ellipsis` show `…` where they only clipped before. The PDF contains only the visible text of such a line, so search and copy do not find the rest. A font without `…` gets three periods. [#347](https://github.com/RentnerKev/RentnerPDF/pull/347)
- Where the OpenType specification leaves a case open, the text shaper now does what HarfRust 0.16.2, a port of HarfBuzz, does: marks, ligatures, vertical text, default ignorable characters and dotted circles for broken syllables. About ninety scripts use the Universal Shaping Engine, including Sinhala, Mongolian and N'Ko, so their glyphs and positions can change. [#349](https://github.com/RentnerKev/RentnerPDF/pull/349) · [#356](https://github.com/RentnerKev/RentnerPDF/pull/356) · [#360](https://github.com/RentnerKev/RentnerPDF/pull/360) · [#361](https://github.com/RentnerKev/RentnerPDF/pull/361) · [#362](https://github.com/RentnerKev/RentnerPDF/pull/362)
- The sidebar of `PdfViewer` gets the Export and Comments tabs and is up to 20 pixels wider. Both tabs follow the `download` option of `toolbar`, and `exportPages` and `annotations` set them separately. While the viewer has the focus, `H` and `C` add a highlight or a comment. [#340](https://github.com/RentnerKev/RentnerPDF/pull/340) · [#351](https://github.com/RentnerKev/RentnerPDF/pull/351)

### Fixes and compatibility

- Vertical text in TrueType fonts without a `VORG` table stands at the right height, and contextual lookups with a nested ligature shape the rest of the text. TrueType hinting in the viewer and in drawn letterheads gives the same points as skrifa. [#344](https://github.com/RentnerKev/RentnerPDF/pull/344)
- In Next.js, `PdfPreview` returns its `fallback` on the server instead of failing, and `createWorkerEngine()` starts with Turbopack without copied files or `assetBaseUrl`. [#329](https://github.com/RentnerKev/RentnerPDF/pull/329)
- Runnable Next.js and TanStack Start examples show the viewer and the live preview from a server route or a Web Worker. The code of the Node.js, Bun and Cloudflare Workers recipes is now type-checked and tested. [#329](https://github.com/RentnerKev/RentnerPDF/pull/329) · [#353](https://github.com/RentnerKev/RentnerPDF/pull/353) · [#354](https://github.com/RentnerKev/RentnerPDF/pull/354)

### Build and verification

- Two builds of one commit give the same bytes for every release artifact, and the `Repeatable builds` workflow checks it. [Repeat a release build](.github/AUTOMATION.md#repeat-a-release-build) · [#337](https://github.com/RentnerKev/RentnerPDF/pull/337)
- CI measures the statement coverage, which is above 90 % for Rust and TypeScript. [#339](https://github.com/RentnerKev/RentnerPDF/pull/339) · [#345](https://github.com/RentnerKev/RentnerPDF/pull/345)
- The toolchain moves to Bun 1.5.0, and Bun's built-in linter replaces oxlint. Applications still need Bun 1.4.0 or later. Unused code and duplicate helpers are removed without changing the public API. [#355](https://github.com/RentnerKev/RentnerPDF/pull/355) · [#365](https://github.com/RentnerKev/RentnerPDF/pull/365)
- New pages describe the governance, architecture, security model and roadmap of the project. [#335](https://github.com/RentnerKev/RentnerPDF/pull/335)

### Performance measurements

v1.3.0 and v1.3.1 ran back to back on the same GitHub Actions runner for each scenario group, and all 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.3.0 run, so v1.3.0 keeps its published figures. This release has no performance work, and generation stays close to v1.3.0. On that basis, throughput for 10,000 invoices rose from 1,822.4 to 1,871.1 documents per second, the HTTP invoice server handled 3,735.0 instead of 3,460.5 PDFs per second with 1.08 instead of 1.30 ms of p99 timer drift, and the native Node.js warm median fell from 266.1 to 254.5 ms for the 500-page statement and from 29.9 to 29.8 ms for 100 pages of text. Some small documents are slower on the benchmark runners: the one-page invoice took 1.67 instead of 1.43 ms on native Node.js, and parallel `render()` calls of it on the native engines reached 2–7 % fewer documents per second. [#366](https://github.com/RentnerKev/RentnerPDF/pull/366)

The live preview shows an edit of the two-page invoice after a median of 73.7 ms through a server route that waits 50 ms and answers at 10 Mbit/s, and after 14.6 ms with the engine in a Web Worker. v1.3.0 reloaded the PDF and needed 464.2 ms. For the 100-page report, the times are 92.9 and 53.3 ms instead of 606.9 ms. In the [viewer comparison](README.md#pdf-viewers), RentnerPDF had the lowest median time to the first visible page for all three documents, for example 174 ms for the one-page invoice against 199 ms with PDF.js. The [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps, and `benchmarks/references/viewer.json` holds every viewer sample. [#326](https://github.com/RentnerKev/RentnerPDF/pull/326) · [#366](https://github.com/RentnerKev/RentnerPDF/pull/366)

## v1.3.0

[v1.2.1...v1.3.0](https://github.com/RentnerKev/RentnerPDF/compare/v1.2.1...v1.3.0)

### Highlights

- **Preview PDFs in your app.** Import `PdfViewer` from `@rentnerkev/pdf/viewer` for React, or use `openPdf` from `@rentnerkev/pdf/viewer/core` to draw pages on a canvas without React. The viewer opens URLs, files and byte buffers in a WebAssembly worker. [#297](https://github.com/RentnerKev/RentnerPDF/pull/297) · [#304](https://github.com/RentnerKev/RentnerPDF/pull/304)
- **Preview a layout directly.** Pass `{ document }` to view a RentnerPDF document before writing a PDF. Zoom and search reuse the layout, and printing or downloading exports the same snapshot. [#304](https://github.com/RentnerKev/RentnerPDF/pull/304)
- **Fill and export PDF forms.** Edit text fields, checkboxes, radio buttons and single-choice controls. The exported PDF includes printable appearances for the changed fields. [#304](https://github.com/RentnerKev/RentnerPDF/pull/304) · [#308](https://github.com/RentnerKev/RentnerPDF/pull/308)
- **The Rust core now handles PDF writing, interpretation, font outlines and OpenType shaping in-tree.** The native and WebAssembly builds have no external Cargo runtime or build dependencies. [#260](https://github.com/RentnerKev/RentnerPDF/pull/260) · [#264](https://github.com/RentnerKev/RentnerPDF/pull/264) · [#301](https://github.com/RentnerKev/RentnerPDF/pull/301) · [#302](https://github.com/RentnerKev/RentnerPDF/pull/302) · [#303](https://github.com/RentnerKev/RentnerPDF/pull/303)

### Viewer and playground

- Navigate with thumbnails, outlines, page numbers or keyboard shortcuts. Select text, search across pages, follow links and switch between single pages and two-page spreads. The viewer prioritizes visible pages over thumbnails and background searches. [#304](https://github.com/RentnerKev/RentnerPDF/pull/304)
- Use `PdfViewerProvider` for shared themes and styles. Per-viewer options customize toolbar groups, icons, selectors and tooltips. The playground uses Lucide icons, themed dropdowns and keyboard-accessible tooltips in both toolbars. Its preview menu also offers the browser's built-in viewer. [#304](https://github.com/RentnerKev/RentnerPDF/pull/304) · [#309](https://github.com/RentnerKev/RentnerPDF/pull/309)
- Open password-protected PDFs locally. Downloads preserve the original encryption. Encrypted documents and password fields stay read-only. Form export reports missing glyphs, and complex scripts in field appearances have limited shaping support. [#304](https://github.com/RentnerKev/RentnerPDF/pull/304) · [#308](https://github.com/RentnerKev/RentnerPDF/pull/308)

### Fixes and compatibility

- The viewer combines HTTP ranges only when the final URL and a strong ETag agree. It falls back to a full response when the server cannot provide a reliable validator and stops if the document changes during loading. [#308](https://github.com/RentnerKev/RentnerPDF/pull/308)
- Page sizes, rotated crops, form fields and destinations respect PDF `/UserUnit`. Links and outlines retain both coordinates, and relative web links use the document's base URI. [#308](https://github.com/RentnerKev/RentnerPDF/pull/308)
- Text shaping restores localized glyphs for Catalan and Macedonian and keeps marks after a zero-width non-joiner in order. Search handles positioned Arabic and Hebrew marks and Greek final sigma. Fonts that rely exclusively on Apple Advanced Typography shaping use nominal glyphs. [#302](https://github.com/RentnerKev/RentnerPDF/pull/302) · [#308](https://github.com/RentnerKev/RentnerPDF/pull/308)
- The new viewer exports are additive. Existing document inputs still use IR schema 1 and render workers still use `rentnerpdf-worker/1`. The Rust core now lives in `core/src`, with the fuzz and text oracle projects under `tools/`. [#303](https://github.com/RentnerKev/RentnerPDF/pull/303) · [#304](https://github.com/RentnerKev/RentnerPDF/pull/304)

### Performance measurements

The OpenType shaper now reuses font tables, glyph lookups and kerning decisions. Layout and PDF writing allocate fewer temporary buffers, and the React components build markup directly for common text and table elements. All nine benchmark documents produced byte-identical PDFs before and after these optimizations on both native and WebAssembly builds. [#310](https://github.com/RentnerKev/RentnerPDF/pull/310)

v1.2.1 and v1.3.0 now run back to back on the same GitHub Actions runner for each scenario group. All 48 paired measurements passed the PDF correctness checks. The [performance table](README.md#performance) projects these results onto the published v1.2.1 run. On that basis, throughput for 10,000 invoices rose from 1,620.8 to 1,822.4 documents per second, and the HTTP invoice server handled 3,460.5 instead of 3,050.0 PDFs per second with 1.30 instead of 1.58 ms of p99 timer drift. The native Node.js warm median fell from 323.7 to 266.1 ms for the 500-page statement and from 36.5 to 29.9 ms for 100 pages of text. On the benchmark runners, it also fell from 2.41 to 1.82 s for 5,000 pages and from 131.2 to 111.1 ms for the 10,000-row table, and WebAssembly took less time for all four long documents. Throughput for some sub-millisecond documents on Bun was lower, for example 645.6 instead of 793.8 documents per second for the image-heavy document on native Bun, while its warm median stayed at about 1.5 ms. The [benchmark report](docs/benchmarks.md) includes runner details, the projection factors, raw data and reproduction steps. [#310](https://github.com/RentnerKev/RentnerPDF/pull/310)

The viewer caches rasterized glyphs, compiles its WebAssembly engine on the page while the worker starts and shows each page as soon as it is painted. The [viewer comparison](README.md#pdf-viewers) measures time to the first visible page in Chromium 159. RentnerPDF had the lowest median and p90 for all three documents. For the one-page invoice, the median was 155 ms with RentnerPDF, 260 ms with Chromium's iframe viewer, 215 ms with React-PDF and 177 ms with PDF.js. For the 500-page statement, RentnerPDF took 172 ms and PDF.js 188 ms. Each result uses 12 fresh browser contexts and includes viewer startup and PDF transfer over localhost. [#310](https://github.com/RentnerKev/RentnerPDF/pull/310)

## v1.2.1

[v1.2.0...v1.2.1](https://github.com/RentnerKev/RentnerPDF/compare/v1.2.0...v1.2.1)

### Highlights

- **Word breaking and overflow wrapping** render the Tailwind word-break and overflow-wrap utilities and the typed `wordBreak` and `overflowWrap` styles, so long URLs, email addresses and identifiers wrap in narrow columns. [#248](https://github.com/RentnerKev/RentnerPDF/pull/248)
- **Styled inline text and links** share one wrapping paragraph with their own fonts, colors, backgrounds and decorations in JSX and React. Each visible link fragment is clickable, and tagged PDFs keep a wrapped link in one `Link` element. [#249](https://github.com/RentnerKev/RentnerPDF/pull/249)
- **White-space modes** render the `whitespace-*`, `text-wrap` and `text-nowrap` utilities and a typed `whiteSpace` style on `Text` and inline runs. [#250](https://github.com/RentnerKev/RentnerPDF/pull/250)
- **122 bug fixes** from a repository-wide review cover text, layout, tables, styling, SVG, PDF output, the package, the playground and the benchmark harness. [#252](https://github.com/RentnerKev/RentnerPDF/pull/252) · [#254](https://github.com/RentnerKev/RentnerPDF/pull/254) · [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)
- **Rendering optimizations** reduce allocations in table layout and text shaping, lower cache contention during concurrent rendering, and streamline PDF content writing and TypeScript encoding. In paired Node.js HTTP invoice tests on two AMD EPYC 9V45 runners, the median throughput gain was 17.4–19.1%, and p99 timer drift fell on both runners. [#258](https://github.com/RentnerKev/RentnerPDF/pull/258) · [Paired S13 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/48536844471)

### Fixes

- Load images and SVGs in data-table custom cells. Keep `flex-wrap` items such as three `w-1/3` boxes on one line. Draw the first `<switch>` child that passes and draws, so Illustrator exports render. Stop `usePdf` from re-rendering equal invoice documents in a loop. [#252](https://github.com/RentnerKev/RentnerPDF/pull/252)
- Leave hidden table rows out of placement, sizes and running totals. Split `break-inside-avoid` rows below repeated headers and give split rows their insets. Shrink absolute boxes and grids to fit, paint translucent border corners once and count markers on the page that draws them. [#254](https://github.com/RentnerKev/RentnerPDF/pull/254)
- Hyphenate each inline run with its own language, keep exact line widths in very long paragraphs and check `maxTextBytes` after tab expansion. Resolve SVG `letter-spacing` against the element's font size and anchor text after the first `dx`/`dy`. Accept `calc()` column widths with negative parts. [#254](https://github.com/RentnerKev/RentnerPDF/pull/254)
- Fix 88 smaller defects in East Asian line breaks, variable fonts, hyphen glyphs, emoji joiners, right-to-left positioning, `double` borders, edge-row table breaks, `color-mix()`, SVG CSS and text positioning, PDF link URIs and dates, asset URLs with a query, WebAssembly trap recovery, workerd retries and invoice address order. [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)

### API

- `@rentnerkev/pdf` exports `createElement` for the classic fallback that JSX transforms use for a `key` after a props spread. [#254](https://github.com/RentnerKev/RentnerPDF/pull/254)
- `Style` adds the optional `wordBreak`, `overflowWrap` and `whiteSpace` fields, and `Link` accepts `src` as a destination alias. All IR changes are additive. [#248](https://github.com/RentnerKev/RentnerPDF/pull/248) · [#249](https://github.com/RentnerKev/RentnerPDF/pull/249) · [#250](https://github.com/RentnerKev/RentnerPDF/pull/250)

### Behavior changes

Existing documents can render differently, or fail where they relied on invalid input:

- Classes that were parsed before now render: `whitespace-normal` turns line feeds into spaces, `truncate` and `whitespace-nowrap` keep text on one line, and the word-break and overflow-wrap utilities change where long words break. [#248](https://github.com/RentnerKev/RentnerPDF/pull/248) · [#250](https://github.com/RentnerKev/RentnerPDF/pull/250)
- Strict mode rejects class forms that Tailwind v4 does not generate, such as `p-.5`, `opacity-50%` and `max-w-auto`, as well as negative font sizes, `border-[3px]/50`, empty font families and an invalid node `lang` in tagged documents. [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)
- `NaN` or `Infinity` anywhere in the IR fails with `INVALID_DOCUMENT` and its path, and `text()` rejects objects and functions. `null`, `undefined` and booleans in `text()` render nothing, as in JSX. [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)
- Factur-X invoice attachments default to the `Alternative` relationship and require an XML MIME type. Attachment names reject the LRM, RLM and ALM marks. [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)
- Invoices order postal code and city by the address country instead of the document language. SVG text starts left to right unless `direction` says otherwise, and author `white-space` overrides `xml:space`. [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)
- Font sizes above 14,400 pt and non-finite line heights warn instead of failing the render. [#254](https://github.com/RentnerKev/RentnerPDF/pull/254)

### Build and verification

- Update the visual-test rasterizer to hayro 0.10.0, the benchmark PDF reader to unpdf 3.0.0 and oxlint to 1.97.0. None of them ship in the published packages. [#246](https://github.com/RentnerKev/RentnerPDF/pull/246) · [#244](https://github.com/RentnerKev/RentnerPDF/pull/244) · [#245](https://github.com/RentnerKev/RentnerPDF/pull/245)
- Render release notes on a pull request only while its version is untagged, and measure benchmark confidence intervals with the Student t quantile. [#254](https://github.com/RentnerKev/RentnerPDF/pull/254) · [#256](https://github.com/RentnerKev/RentnerPDF/pull/256)

### Performance measurements

The report compares the published v1.2.0 results with the v1.2.1 candidate measurements from a separate GitHub Actions run. It records both runner environments and includes the raw results. The README retains the published pdfmake and React-PDF reference measurements. [Benchmark report](docs/benchmarks.md) · [Performance table](README.md#performance)

## v1.2.0

[v1.1.0...v1.2.0](https://github.com/RentnerKev/RentnerPDF/compare/v1.1.0...v1.2.0)

### Highlights

- **Raster image diagnostics** report effective resolution, dimensions and embedded bytes for each placement in `renderDetailed().imageDiagnostics`. [#208](https://github.com/RentnerKev/RentnerPDF/pull/208)
- **In-tree layout and letterhead import** handle block, flex and grid layouts and read existing PDF pages and resources. [#235](https://github.com/RentnerKev/RentnerPDF/pull/235) · [#234](https://github.com/RentnerKev/RentnerPDF/pull/234) · [#221](https://github.com/RentnerKev/RentnerPDF/pull/221)
- **Native and WebAssembly bindings** use first-party implementations with the same TypeScript entry points. [#184](https://github.com/RentnerKev/RentnerPDF/pull/184) · [#187](https://github.com/RentnerKev/RentnerPDF/pull/187)
- **In-tree PDF and raster processing** covers image decoding, DEFLATE, PDF writing, metadata, font subsetting and SVG glyph preparation. [#208](https://github.com/RentnerKev/RentnerPDF/pull/208) · [#223](https://github.com/RentnerKev/RentnerPDF/pull/223) · [#225](https://github.com/RentnerKev/RentnerPDF/pull/225) · [#237](https://github.com/RentnerKev/RentnerPDF/pull/237)

### Rendering and compatibility

- Reuse font subsets and shaped text in repeated table renders. Skip line breaking for width-only measurements and improve DEFLATE match indexing in WebAssembly. [#191](https://github.com/RentnerKev/RentnerPDF/pull/191) · [#193](https://github.com/RentnerKev/RentnerPDF/pull/193) · [#199](https://github.com/RentnerKev/RentnerPDF/pull/199) · [#209](https://github.com/RentnerKev/RentnerPDF/pull/209)
- Lower native peak RSS under concurrent invoice loads by freeing finished N-API render buffers without extra copies, streamline multi-page PDF emission and compression, and skip async promise overhead for synchronous JSX renders. [#241](https://github.com/RentnerKev/RentnerPDF/pull/241)
- Update the optional PDF signing peers to `@libpdf/core@0.5.4` and `pkijs@4.0.1`. [#196](https://github.com/RentnerKev/RentnerPDF/pull/196) · [#203](https://github.com/RentnerKev/RentnerPDF/pull/203)

### Performance measurements

The [release benchmark report](docs/benchmarks.md) compares v1.2.0 with v1.1.0 on matching GitHub-hosted Linux runners and includes the raw results. The README includes the v1.2.0 focus measurements alongside the previously published RentnerPDF, pdfmake and React-PDF results.

## v1.1.0

[v1.0.2...v1.1.0](https://github.com/RentnerKev/RentnerPDF/compare/v1.0.2...v1.1.0)

### Features

- Generate Factur-X EN 16931 and XRechnung CII or UBL XML for invoices and credit notes from one invoice model. Embed Factur-X XML in PDF/A-3. [#128](https://github.com/RentnerKev/RentnerPDF/pull/128)
- Add fillable text fields, checkboxes and optional external PAdES B-B and B-T signing. [#148](https://github.com/RentnerKev/RentnerPDF/pull/148) · [#149](https://github.com/RentnerKev/RentnerPDF/pull/149)
- Extend tagged PDF structure and PDF/A support. Add custom XMP metadata, letterheads, trim and bleed boxes. [#137](https://github.com/RentnerKev/RentnerPDF/pull/137) · [#123](https://github.com/RentnerKev/RentnerPDF/pull/123) · [#120](https://github.com/RentnerKev/RentnerPDF/pull/120)
- Add table-of-contents entries, page references, custom data-table cells, rows that can split across pages and mirrored margins. [#134](https://github.com/RentnerKev/RentnerPDF/pull/134) · [#121](https://github.com/RentnerKev/RentnerPDF/pull/121)
- Add language-aware font fallback, document-level hyphenation, opt-in synthetic font faces and OpenType SVG color glyphs. Improve justification for Japanese, Chinese and Thai text. [#133](https://github.com/RentnerKev/RentnerPDF/pull/133) · [#150](https://github.com/RentnerKev/RentnerPDF/pull/150) · [#136](https://github.com/RentnerKev/RentnerPDF/pull/136) · [#140](https://github.com/RentnerKev/RentnerPDF/pull/140) · [#146](https://github.com/RentnerKev/RentnerPDF/pull/146) · [#147](https://github.com/RentnerKev/RentnerPDF/pull/147)

### Installation and runtime

- `@rentnerkev/pdf` ships WebAssembly and declares six same-version optional native packages. Package managers select the matching addon by OS, architecture and Linux libc. Install dependencies for the deployment target. Omitting optional packages gives a WebAssembly-only installation with the default `auto` backend. [#159](https://github.com/RentnerKev/RentnerPDF/pull/159)
- Support Cloudflare Workers and verify Deno, Next.js standalone and Nitro from the installed packages. Keep engine assets out of client bundles and exercise browser previews in Chromium and Firefox. [#122](https://github.com/RentnerKev/RentnerPDF/pull/122) · [#119](https://github.com/RentnerKev/RentnerPDF/pull/119) · [#116](https://github.com/RentnerKev/RentnerPDF/pull/116) · [#118](https://github.com/RentnerKev/RentnerPDF/pull/118)

### Performance

- Stream page output to lower peak memory. Reduce text shaping, layout, PDF writing and TypeScript-to-engine overhead. Shrink the WebAssembly download and improve its startup. [#154](https://github.com/RentnerKev/RentnerPDF/pull/154) · [#155](https://github.com/RentnerKev/RentnerPDF/pull/155) · [#156](https://github.com/RentnerKev/RentnerPDF/pull/156) · [#157](https://github.com/RentnerKev/RentnerPDF/pull/157) · [#158](https://github.com/RentnerKev/RentnerPDF/pull/158)

### Fixes

- Validate PDF streams before embedding letterheads, report structured engine errors with paths and honor explicit soft hyphens in right-to-left text. [#152](https://github.com/RentnerKev/RentnerPDF/pull/152) · [#117](https://github.com/RentnerKev/RentnerPDF/pull/117) · [#145](https://github.com/RentnerKev/RentnerPDF/pull/145)
- Count unread results toward the `renderMany().concurrency` limit.
- Accept explicitly typed and reusable plain `TableColumn<Row>[]` in JSX, React and the table factory.
- Clip PDF link hit areas to their visible overflow bounds on each page.
- Reject non-ASCII PostScript names when registering fonts and report `UNSUPPORTED_FONT` before rendering.
- Use the upstream TrueType reader fix for empty glyphs with padding.

## v1.0.2

[v1.0.1...v1.0.2](https://github.com/RentnerKev/RentnerPDF/compare/v1.0.1...v1.0.2)

### Security

- Bound resource use when parsing SVG, resolving theme and inline styles, caching assets, and laying out markers, text fields, and number formats.
- Check render and font sizes before copying data across the native and WebAssembly boundaries. Handle errors consistently in native markup diagnostics.

### Fixes

- Honor the table header repeat style and keep shaping cache entries distinct when their context boundaries differ.
- Reject invalid limits in both engine bindings and catch native engine initialization panics.
- Keep the previous PDF visible until a replacement is ready, reuse completed renders when React Activity reveals a preview, and clear the React and playground previews when their document is removed. Avoid re-rendering equivalent dates.
- Show the idle state for an empty playground editor and enforce local access and request limits on its development server.
- Make the bundled declarations resolve under TypeScript 5.7 and later with NodeNext and bundler module resolution.
- Fix worker initialization cleanup, the `ir` declaration lookup in `/ai`, and the Vite client guard for `/ai`.
- Recognize the same 148 standard CSS named colors in document styles and SVG.

### Performance

- Load engine bindings and default fonts in parallel, transfer encoder-owned buffers to the worker, and keep Node.js URL and file modules out of browser worker bundles.
- Speed up columnar table encoding on Node.js and Bun while preserving exact buffer lengths and the existing wire format.
- Speed up font startup and straightforward left-to-right text, reuse styles across table cells, and reduce allocation in layout, SVG, and glyph output.

### Build and verification

- Consolidate the TypeScript distribution build, package WebAssembly in clean verification builds, and validate the package inventory. The package ships all engine variants in one `@rentnerkev/pdf` tarball. The benchmark measures each local engine footprint separately.
- Pin CI build tools, validate workflow configuration against the trusted base, reject artifact digest mismatches, and check lockfile drift when crate manifests change.

## v1.0.1

`@rentnerkev/pdf/ai` gives local Node.js and Bun tools and AI agents read-only access to the installed package: its README, the usage guide, selected manifest fields and the public TypeScript declarations, as in the other Rentner packages. The npm package now ships `docs/usage.md` for this entry. The README links the read-only MCP server of the RentnerPackages website.

[v1.0.0...v1.0.1](https://github.com/RentnerKev/RentnerPDF/compare/v1.0.0...v1.0.1)

### 🌟 Features

- add the read-only /ai documentation entry ([c3154ce](https://github.com/RentnerKev/RentnerPDF/commit/c3154ce8f3297c0c29f686f69cb83e6ff8cdd9df))

## v1.0.0

This release stabilizes the documented TypeScript API and IR v1 under SemVer. The npm package bundles all six native engines and WebAssembly. The worker engine, React preview, Vite plugin, and `renderToStream()` are experimental. The npm release uses Trusted Publishing with provenance.

[v0.1.1...v1.0.0](https://github.com/RentnerKev/RentnerPDF/compare/v0.1.1...v1.0.0)

## v0.1.1

The npm package ships the TypeScript API, all six native engines and WebAssembly in one tarball. The runtime selects the engine for the current host.

[v0.1.0...v0.1.1](https://github.com/RentnerKev/RentnerPDF/compare/v0.1.0...v0.1.1)

### 🌟 Features

- **release:** bundle all engines in @rentnerkev/pdf ([528654b](https://github.com/RentnerKev/RentnerPDF/commit/528654b799da57c8869e01554d261694de92f283))

### 🐛 Fixes

- **release:** wait for staged npm tarballs ([1b12fd4](https://github.com/RentnerKev/RentnerPDF/commit/1b12fd4a08dd5029e87859c7dac84eb745f0d59f))
- **release:** read scoped npm channels from package metadata ([88e9853](https://github.com/RentnerKev/RentnerPDF/commit/88e98539465c77f0bc2fd3f6b701033ba677f37f))
- **release:** start the pinned npm CLI ([e237eda](https://github.com/RentnerKev/RentnerPDF/commit/e237edab44b36ae8f9d263916379be0c81121d3c))

## v0.1.0

This GitHub release introduced the Phase 7 TypeScript API and IR schema version 1. Raw IR documents accept explicit `null` only for page variant overrides.

### 💥 Breaking Changes

- apply the Phase 7 API decisions ([37a8e2f](https://github.com/RentnerKev/RentnerPDF/commit/37a8e2f63c6f6a55f525ead521c9af9d15760375))

### 🌟 Features

- enforce raster and letterhead render budgets ([b8ef1bd](https://github.com/RentnerKev/RentnerPDF/commit/b8ef1bd55d0500368f165cb36ac506fe478f4878))
- **benchmarks:** cap S11 at 30 minutes per library and add report notes ([f15f38e](https://github.com/RentnerKev/RentnerPDF/commit/f15f38ea4c489b5b8f5d11a962e29554d8fcdc6a))
- **benchmarks:** warm medians in the local section of the report page ([007c4ee](https://github.com/RentnerKev/RentnerPDF/commit/007c4ee0364fe9b27c2fb76a5dd317ab8b6bbe71))
- **benchmarks:** name every commit of a local run on the report page ([dfe9e27](https://github.com/RentnerKev/RentnerPDF/commit/dfe9e2717698d8d4e9163766c17f2519de84113e))
- **benchmarks:** reproduction, caveats and local runs on the report page ([1741bcd](https://github.com/RentnerKev/RentnerPDF/commit/1741bcd33288368920f55ee52da449f886cf70c6))
- add the engine lifecycle with registerFont and close ([a449936](https://github.com/RentnerKev/RentnerPDF/commit/a449936e190c79035d8b2c8af4b84640abd8f6bd))
- **core:** register fonts on a running engine and close native handles ([abf89eb](https://github.com/RentnerKev/RentnerPDF/commit/abf89eb1f648f1f2a45b32505d04f98017f302cc))
- add hyphenation, justification and optimal line breaking to the text pipeline ([74eb625](https://github.com/RentnerKev/RentnerPDF/commit/74eb625b9ea5c1b25e5a74dd6f761390b24570da))
- commit the preliminary benchmark report and run measurements on demand only ([b337331](https://github.com/RentnerKev/RentnerPDF/commit/b3373316b2b8695880cfe49547989f4d8433c8e3))
- rebase the budgets on the engine thread pool from main ([26ea877](https://github.com/RentnerKev/RentnerPDF/commit/26ea877ff35790efb379a092027e18d853f4cebc))
- stop benchmark children at three quarters of the machine's memory ([f7e8833](https://github.com/RentnerKev/RentnerPDF/commit/f7e8833c290d7421bc06f6235cbf487e792ec62d))
- set the budget baselines and tolerances from hosted-runner variance runs ([e82c4d8](https://github.com/RentnerKev/RentnerPDF/commit/e82c4d848034d662157121fff9b22bd750d1b8d1))
- keep partial benchmark results and document the budgets and the report ([b73bad1](https://github.com/RentnerKev/RentnerPDF/commit/b73bad16efe549edc53686e3a1e2b4292c7b7188))
- add the S8, S9, S10, S11 and S13 benchmarks, CI budgets and the report workflow ([059946f](https://github.com/RentnerKev/RentnerPDF/commit/059946fed7fad182b6af1138e97285c7c3d42af6))
- add tagged PDF and PDF/UA-1 output ([079913b](https://github.com/RentnerKev/RentnerPDF/commit/079913b70afb95198733a8f6ace719f592b864e8))
- add PDF/A output, attachments and the Factur-X descriptor ([18b1357](https://github.com/RentnerKev/RentnerPDF/commit/18b1357dd11adfa7152070026ccde4622b988696))
- **text:** add bidi helpers, emoji-aware fallback, variable fonts and dir ([6c3e5b6](https://github.com/RentnerKev/RentnerPDF/commit/6c3e5b632bc2aecc06d1ab8834816054983bd023))
- render the playground in a Web Worker ([9688bb6](https://github.com/RentnerKev/RentnerPDF/commit/9688bb68b735f8fe724c8763f9c98d58192a325c))
- add usePdf and PdfPreview for live browser previews ([5462e31](https://github.com/RentnerKev/RentnerPDF/commit/5462e318dd386aef03d9beb802df581d2d48cd9e))
- add a Web Worker engine for the WebAssembly backend ([c95c414](https://github.com/RentnerKev/RentnerPDF/commit/c95c4140e73bd7c0a6d3265c897cc3281baa1a85))
- add renderMany, renderToStream, signals and engine limits to the TS API ([8eb80d6](https://github.com/RentnerKev/RentnerPDF/commit/8eb80d6b5b5a1254c70374707d091911a30bdbbd))
- add engine threads, shaped-run cache, cancellation and limits ([6dababe](https://github.com/RentnerKev/RentnerPDF/commit/6dababeb04866ef8e510a358223e920133ab631e))
- add usage guide, React-PDF migration notes and playground alpha ([f3dd404](https://github.com/RentnerKev/RentnerPDF/commit/f3dd4045c01e1cb6141cc04be45c91a7146c3b2f))
- add the Vite plugin and trace-friendly package loading ([70c882e](https://github.com/RentnerKev/RentnerPDF/commit/70c882ed91c2a12d16a7d4987b2f5fd1abe3f9f3))
- add the themed corpus document, IntelliSense check and docs ([9d62680](https://github.com/RentnerKev/RentnerPDF/commit/9d62680d11db73b9d4e01582a79ab05e99fad8fe))
- pass themes through the bindings and add themeFromCss ([cfa6152](https://github.com/RentnerKev/RentnerPDF/commit/cfa61528ad6b3803819bd63871bf26253005e8d9))
- read app themes and check className coverage against Tailwind ([dcc53a7](https://github.com/RentnerKev/RentnerPDF/commit/dcc53a7fd3e321b23a071288cb4755bb09a79c4c))
- **benchmarks:** add S14 authoring paths ([a357f75](https://github.com/RentnerKev/RentnerPDF/commit/a357f751832e2aed6c8cc75baf0075203aa34adb))
- add @rentnerkev/pdf/react with renderToPdf ([6ed110e](https://github.com/RentnerKev/RentnerPDF/commit/6ed110ee91047060e264f23c16d4c4d1b1772f9a))
- **core:** parse the React path's markup into the IR ([5a5103e](https://github.com/RentnerKev/RentnerPDF/commit/5a5103ea8b6175f837133b3480a05ed272aa37e8))
- add page templates, placeholders and wrap diagnostics ([66d8bb6](https://github.com/RentnerKev/RentnerPDF/commit/66d8bb6a4b0177dddd03ad2968d821fe4c35a3b7))
- add data-driven tables with the columnar channel ([3cbff69](https://github.com/RentnerKev/RentnerPDF/commit/3cbff69d6161e0b556085867c33a25e7117b4f78))
- render the S2 invoice benchmark with RentnerPDF tables ([78999c2](https://github.com/RentnerKev/RentnerPDF/commit/78999c2d6f363709d703118160869e05b45bb999))
- add Table, Row and Cell components and factories ([387a588](https://github.com/RentnerKev/RentnerPDF/commit/387a588c68ab6c2bdbd87302fef7ecaecd175067))
- add element-based tables to the core ([c94689c](https://github.com/RentnerKev/RentnerPDF/commit/c94689c9d1b98695432e93dbbc54b1132e7f65e1))
- **bench:** add S5, an image catalog with 50 JPEGs and 20 alpha PNGs ([68e7c92](https://github.com/RentnerKev/RentnerPDF/commit/68e7c920357e7ed005bf4f21256952fb71d378a3))
- add PDF letterheads drawn behind page content ([de6a971](https://github.com/RentnerKev/RentnerPDF/commit/de6a9711c02472c27afa317bee099c29882f27ff))
- add links, anchors, the document outline and more metadata ([1ec2a84](https://github.com/RentnerKev/RentnerPDF/commit/1ec2a84971cb998a4f4208ba600dc50a4620088e))
- add the Svg component, drawn as vectors with krilla-svg ([bf7bfa6](https://github.com/RentnerKev/RentnerPDF/commit/bf7bfa62aaffac2b7b67e16b9886e89f501dd980))
- **core:** cache decoded images per engine and check pixels first ([78b0a47](https://github.com/RentnerKev/RentnerPDF/commit/78b0a47c134e54f31ce8f2a5b58a960013f83bed))
- **web:** add the WebAssembly backend ([3b2fb31](https://github.com/RentnerKev/RentnerPDF/commit/3b2fb31f8d5c5412c4569dcee2980812d5469807))
- **web:** add Image, PageBreak and Keep with an asset channel ([ec2ecfd](https://github.com/RentnerKev/RentnerPDF/commit/ec2ecfdff074c971535a68b3847def5d7f19c943))
- **core:** render images from asset buffers ([3700caa](https://github.com/RentnerKev/RentnerPDF/commit/3700caa012fab2b02a1c4434a80a64cdede44aa8))
- **benchmarks:** add scenario S3, a 100-page text report ([ba76583](https://github.com/RentnerKev/RentnerPDF/commit/ba76583ee378df6c67147784ce7455d87933c483))
- **web:** add the own JSX runtime and the authoring API ([10d491c](https://github.com/RentnerKev/RentnerPDF/commit/10d491c73942d9adcbdc73d80bbcc463127dafc4))
- **layout:** add block, flex and grid layout with pagination ([a292441](https://github.com/RentnerKev/RentnerPDF/commit/a292441785052f6c108ab6374fb614d461c1447c))
- **text:** add the text pipeline and bundle Noto Sans as default font ([0bfa0e9](https://github.com/RentnerKev/RentnerPDF/commit/0bfa0e9eeeba0ae175616fa422e69be546502c82))
- **style:** add className with Tailwind semantics and the built-in theme ([db9f51e](https://github.com/RentnerKev/RentnerPDF/commit/db9f51edd5c9156e1e8dc3c8fc42e48b962d8d1d))
- **engine:** add IR v0 and the end-to-end engine skeleton ([64f8b7e](https://github.com/RentnerKev/RentnerPDF/commit/64f8b7e6d4bcdf22bc71e2c09bdd46c6dcdffb86))
- add pagination model spike ([6caa583](https://github.com/RentnerKev/RentnerPDF/commit/6caa583e4edf1201be82f9ee63a8c57f5ed31016))
- **spike:** add React integration paths and measurements for Spike E ([504babf](https://github.com/RentnerKev/RentnerPDF/commit/504babff5f6b57e13585c86a0a1fd17339cd5b5f))
- **spike:** add React markup parser prototype for Spike E ([b9a8e39](https://github.com/RentnerKev/RentnerPDF/commit/b9a8e39ef24bf8a3e38e92f52916b91b87cab222))
- add table-driven className parser prototype ([b839867](https://github.com/RentnerKev/RentnerPDF/commit/b83986744b087f0b8b92ebf196b4b4f23dec31dc))
- add Tailwind tooling checks for the className spike ([5463ea6](https://github.com/RentnerKev/RentnerPDF/commit/5463ea6dac16254cae081490e3660a0eb6d2f167))
- add text stack spike ([879c87d](https://github.com/RentnerKev/RentnerPDF/commit/879c87dbda18295cb70345aa03340c72030783f8))
- add krilla capability spike ([11a9ab1](https://github.com/RentnerKev/RentnerPDF/commit/11a9ab1544ecc2e1618638d7dadd19f518f36d3d))
- **spike:** add boundary transfer benchmark harness ([1d0373b](https://github.com/RentnerKev/RentnerPDF/commit/1d0373b7e441255ccd80f1956470cc43cb33521c))
- **spike:** add boundary transfer IR and decoders ([b53dd5f](https://github.com/RentnerKev/RentnerPDF/commit/b53dd5fa56dfc769fd38b657db9d7732c32f67eb))
- add distribution proof for native and WASM packages ([919d043](https://github.com/RentnerKev/RentnerPDF/commit/919d043c066389b3ef60be8c3b575781d345c803))

### 🐛 Fixes

- **text:** finish bidi and hyphenation verification ([05faddc](https://github.com/RentnerKev/RentnerPDF/commit/05faddc1e157ad5410549f309496f313b27a24bc))
- keep columnar IR types internal ([0553eeb](https://github.com/RentnerKev/RentnerPDF/commit/0553eeb295c50100efe31b6e4d2b1aa190b5c888))
- **fonts:** refuse fonts whose name table subsetter cannot subset ([f4e8884](https://github.com/RentnerKev/RentnerPDF/commit/f4e8884c55c8ec6e494614cffcf912502d512c8d))
- **benchmarks:** singular wording for one missing scenario ([234d28c](https://github.com/RentnerKev/RentnerPDF/commit/234d28cffaae09d38d756e781d0418388d54bee2))
- keep Tailwind CSS v4 font-size semantics with tailwind-merge 3.7.2 ([b6fd37d](https://github.com/RentnerKev/RentnerPDF/commit/b6fd37d09732271646f2a2507b197a332e048437))
- **benchmarks:** hoist the result reader of bench:publish ([2d23ec3](https://github.com/RentnerKev/RentnerPDF/commit/2d23ec3e4548d0f0d75ca085be7f0dfadaccbecf))
- check byte limits and restart the WebAssembly module after a trap ([7824966](https://github.com/RentnerKev/RentnerPDF/commit/7824966616e64e93b55d27d0b920ca4ecbb7320f))
- take hayro-write 0.9 for letterheads over krilla's pin ([9c5faee](https://github.com/RentnerKev/RentnerPDF/commit/9c5faeeb1e6089c7d71b7d838cf28597dc7c1454))
- refuse fonts with units per em outside 16 to 16384 ([3b5f96a](https://github.com/RentnerKev/RentnerPDF/commit/3b5f96ae9cb134df3e9193977e295799cd64ba89))
- refuse fonts with contourless glyphs that carry point data ([93744ae](https://github.com/RentnerKev/RentnerPDF/commit/93744ae645f739590522c03e10eddd3518094f8f))
- draw .notdef for glyph ids beyond 16 bits ([bae704f](https://github.com/RentnerKev/RentnerPDF/commit/bae704fc63e8bdce9c3e5b2f7b4b37e1b656fd1d))
- count SVG style rules before simplecss parses them ([def84c9](https://github.com/RentnerKev/RentnerPDF/commit/def84c9e41506639013542270d068b14c98cca3a))
- confine theme package imports and bound theme warnings ([7b2ca24](https://github.com/RentnerKev/RentnerPDF/commit/7b2ca24981b91a87b8bffe5e2982ed5c294fc67c))
- bound balanced and total-fit line breaking ([a434ea2](https://github.com/RentnerKev/RentnerPDF/commit/a434ea2d7a31c51d568242e3da944b26d04f1422))
- keep metadata and attachment names from breaking the XMP packet ([ccd9989](https://github.com/RentnerKev/RentnerPDF/commit/ccd9989d1de9fa731df55cc55241a41fc673cc1e))
- measure what usvg builds from an SVG before converting it ([fb5b5db](https://github.com/RentnerKev/RentnerPDF/commit/fb5b5dbf6200d2887bd8d3ec4070b1512f8b2a9c))
- keep a broken soft hyphen's advance on its hyphen glyph ([49eac13](https://github.com/RentnerKev/RentnerPDF/commit/49eac132de8269c7ada2d285e75da8e4b39a7bf4))
- satisfy lint and add hypher to the oracle and fuzz lockfiles ([d41188a](https://github.com/RentnerKev/RentnerPDF/commit/d41188a8cf8cbe478774a5569a846c5f2f37e0e1))
- keep breaking past a hyphenation point whose hyphen does not fit ([58cc0c5](https://github.com/RentnerKev/RentnerPDF/commit/58cc0c500db7e85d4e09532e6e20d2f7ee355f94))
- keep every budget tolerance at three times its measured spread ([c54933f](https://github.com/RentnerKev/RentnerPDF/commit/c54933fcd5bc164ca9deff91f0fe292ae6e2b01b))
- print GiB and singular worker labels in the benchmark report ([1ab9eff](https://github.com/RentnerKev/RentnerPDF/commit/1ab9efff29270efc28c30ce930fd72a87b342520))
- validate the S6 corpus with the corpus fonts and test the TS API ([fc46a5d](https://github.com/RentnerKev/RentnerPDF/commit/fc46a5d7b9bde485466e3bae6bf145359c329ed2))
- keep the worker engine when a second init arrives ([53c565b](https://github.com/RentnerKev/RentnerPDF/commit/53c565ba3c82d59f458bac6a58d724dc436eddfe))
- address the CodeQL findings in the framework check scripts ([99aaa75](https://github.com/RentnerKev/RentnerPDF/commit/99aaa7581fc6a60c23108e0fc1b30162f7f7135a))
- keep the platform requires visible to Next.js output tracing ([ebc3543](https://github.com/RentnerKev/RentnerPDF/commit/ebc3543b9907f20c5bbcddb17c5a96f0e59a0c8b))
- create the native loader's require on first use ([fcf0f1c](https://github.com/RentnerKev/RentnerPDF/commit/fcf0f1c5e8f5b0d426d3d9d38cfd65895ef478ac))
- read theme files through one handle with a bounded read ([63c8f87](https://github.com/RentnerKev/RentnerPDF/commit/63c8f873dc8bcb181ccb5d93e36c319ccc94accf))
- let the large table scenarios finish for every library ([e3c5e3d](https://github.com/RentnerKev/RentnerPDF/commit/e3c5e3d947005197f2ef924e47397e291cfc1fac))
- form flex and grid bands from layout order ([4c9acf0](https://github.com/RentnerKev/RentnerPDF/commit/4c9acf0a23f2d965f9f06ff4ec8e1385dcde3be3))
- measure text boxes at their final width and truncate trailing page space ([4c45330](https://github.com/RentnerKev/RentnerPDF/commit/4c453308d5fed0d9971ae03d2695295d79c7b691))
- **layout:** measure page-level absolute insets from the paper edges ([e7f23b7](https://github.com/RentnerKev/RentnerPDF/commit/e7f23b7c36a995d42c039173760a32516c99f22a))
- **layout:** place positioned boxes when a flex or grid container splits ([7a1323c](https://github.com/RentnerKev/RentnerPDF/commit/7a1323c7b8d8d15e2207be793ac7b4b99c6a416e))
- **spike:** read the native addon once when measuring its size ([c052550](https://github.com/RentnerKev/RentnerPDF/commit/c052550a2e83de0487874908ae7342c0802a5715))
- write spike font downloads atomically ([fff7a66](https://github.com/RentnerKev/RentnerPDF/commit/fff7a66e7b1ecb68f465c88c3f869f7dcac75ebf))
- **ci:** route only the @rentnerkev scope to the local registry ([83de1ad](https://github.com/RentnerKev/RentnerPDF/commit/83de1addecfdf473fe5a63fe350975169894c942))
- align license, native loader and CI checks ([9e27b7b](https://github.com/RentnerKev/RentnerPDF/commit/9e27b7b469d7f26c9ef1fb31467d900319514fb1))

### ⚡ Performance

- shrink layout boxes from 1,376 to 296 bytes ([3604501](https://github.com/RentnerKev/RentnerPDF/commit/3604501a8dfe3c45b2454063a63052af997035ce))
- reserve the box arena and drop styles after the tree is built ([c51322c](https://github.com/RentnerKev/RentnerPDF/commit/c51322c719ef07ed543df57190daa0b3d40d49f6))
- reserve shaped-text vectors per run ([c8561c8](https://github.com/RentnerKev/RentnerPDF/commit/c8561c8289f2d3494f15dbcc679c4cc6ae86e12c))
- admit shaped runs on their second occurrence ([c2525e8](https://github.com/RentnerKev/RentnerPDF/commit/c2525e81e6c5f8971bbfab456ad1d34badad7774))

### ♻️ Refactoring

- **text:** hyphenate with own Knuth–Liang tries instead of hypher ([e6aeb14](https://github.com/RentnerKev/RentnerPDF/commit/e6aeb14b6559ad99b71394038810e61b5cbffcc6))
- **assets:** read image headers with own readers instead of imagesize ([8c357b1](https://github.com/RentnerKev/RentnerPDF/commit/8c357b19f9add3607af0dbb0409f9e10f2c29311))
- complete the native SVG converter ([ff81166](https://github.com/RentnerKev/RentnerPDF/commit/ff81166f8f57ff06946eead1939bcca2d04884ba))
- borrow image paths for writer error locations ([5cf175f](https://github.com/RentnerKev/RentnerPDF/commit/5cf175f70e11357be4215c6331c1c2cd7618e256))
- share engine option preparation and input evaluation ([b806654](https://github.com/RentnerKev/RentnerPDF/commit/b806654896ef08200641f556c479b39abe477184))

### 📦 Dependencies

- Bump the routine-updates group across 1 directory with 2 updates ([34dff9b](https://github.com/RentnerKev/RentnerPDF/commit/34dff9b336c47c785e599f9fdb49576801de96eb))
- Bump imagesize from 0.14.0 to 0.15.0 in /core (#55) ([dd1f068](https://github.com/RentnerKev/RentnerPDF/commit/dd1f068d0b67399af5ec715d0e2c430fc3d73717))
- Bump @types/node in /benchmarks in the routine-updates group (#12) ([9bd07f4](https://github.com/RentnerKev/RentnerPDF/commit/9bd07f467444badc359d38fbac9249e7f22cd6ac))

### 📦 Build

- add a profiling profile with symbols and line tables ([a4ce01a](https://github.com/RentnerKev/RentnerPDF/commit/a4ce01ab8cb0fa84239b1fb8b40daac3d7dcf1d9))
- drop the name section from the release WebAssembly module ([94c30da](https://github.com/RentnerKev/RentnerPDF/commit/94c30da0f7986c199cbac50115f11419d86fbbc6))
- use fat LTO and one codegen unit for release builds ([269f1cd](https://github.com/RentnerKev/RentnerPDF/commit/269f1cda1db4989ab3a0aa4801b9f44f0314b3e7))

### 🤖 CI

- re-baseline the performance budgets on the finished engine ([21d8039](https://github.com/RentnerKev/RentnerPDF/commit/21d8039b1151faa966ea0d514f6e35ea7a485e72))
- enforce the performance budgets in two tiers ([d61af3b](https://github.com/RentnerKev/RentnerPDF/commit/d61af3b5b05ea1f2196567917c18c1b41654aae5))
- run S11 and S12 in separate report jobs ([8c29d5d](https://github.com/RentnerKev/RentnerPDF/commit/8c29d5d3b36bc8150e3e95c1eff5f3b7f569709a))
- validate the corpus as PDF/UA-1 with veraPDF ([8111280](https://github.com/RentnerKev/RentnerPDF/commit/8111280ec337fa6065b2ff5c8e1d1268317a78ad))
- test the React path on React 19.0, latest and canary ([c8ee0d9](https://github.com/RentnerKev/RentnerPDF/commit/c8ee0d965c2f7fe6c4b35e67f5f5b6bf43720326))
- run the rendering suites on Linux and Windows only ([32a135a](https://github.com/RentnerKev/RentnerPDF/commit/32a135a2885fd7d922d9842521422bb5d346973f))
- skip the setup-bun cache on the Windows ARM consumer job ([207d5cc](https://github.com/RentnerKev/RentnerPDF/commit/207d5cc8eade000482cf4156d9997bf26f32ebfc))
- compare rendered bytes even when a rendering suite fails ([abbad21](https://github.com/RentnerKev/RentnerPDF/commit/abbad21d576e49781dabce6be1c3f4c23f1a3036))
- run the rendering suites on Linux, Windows and macOS ([cd5749e](https://github.com/RentnerKev/RentnerPDF/commit/cd5749e549708cd95411c1c94e137deff82e4c41))
- **benchmarks:** build RentnerPDF before running its adapter ([6be8283](https://github.com/RentnerKev/RentnerPDF/commit/6be8283e0176461a94fb0fbd7dea68a0c844c5da))
- Bump the routine-updates group with 2 updates (#1) ([af9aaf3](https://github.com/RentnerKev/RentnerPDF/commit/af9aaf30ad5cf22b37e5765b080326b672b8ab8d))

### 📝 Docs

- record the Phase 7 decisions and mark experimental parts ([c9c238c](https://github.com/RentnerKev/RentnerPDF/commit/c9c238cd39d4ca156c856ae02439081be8e22e28))
- the subsetter name table overflow in the security review ([51b52ff](https://github.com/RentnerKev/RentnerPDF/commit/51b52ff1532a52d9f93c1e6855e1f58a571b31eb))
- S11's time limit and its absence from the final hosted run ([f51638a](https://github.com/RentnerKev/RentnerPDF/commit/f51638a3f76ad065246005c217f6077dd1c0bb80))
- the final benchmark report ([eea4591](https://github.com/RentnerKev/RentnerPDF/commit/eea4591d2f596dc128fb042e21713f9bc3b232c3))
- order the S12 memory table by size ([91cc240](https://github.com/RentnerKev/RentnerPDF/commit/91cc24050393186dc20b4b75ba3849c589556cef))
- performance summary in the README, S13 and text-heavy findings ([cd0f448](https://github.com/RentnerKev/RentnerPDF/commit/cd0f44843477aed4ddd91acf984c3bbf967e5582))
- record the profiling pass, the budget tiers and the Phase 4 exit ([948d0fb](https://github.com/RentnerKev/RentnerPDF/commit/948d0fb74e9eedd288675b75964d6ee228b552c5))
- describe hayro-write's Crypt filter handling precisely ([52677ed](https://github.com/RentnerKev/RentnerPDF/commit/52677ed4596745a793417d05012cbadd8bb3fa0a))
- record the follow-ups of the Phase 7 security review ([3a3013e](https://github.com/RentnerKev/RentnerPDF/commit/3a3013e222e151b269c20468aecce445cd5f1cf6))
- record the units-per-em panic ([7257161](https://github.com/RentnerKev/RentnerPDF/commit/7257161c415367ad230301e1d5387fd9c1c1b989))
- record the second font panic the fuzzer found ([6dfe73b](https://github.com/RentnerKev/RentnerPDF/commit/6dfe73bbcf7e95bdd46aa3c7cb8bc66f45b317ee))
- record the first fuzz campaign and the letterhead parser panic ([4d16615](https://github.com/RentnerKev/RentnerPDF/commit/4d16615e67cb851e69c2953df3b8f2a9fac9d4e4))
- note the style rule count in the SVG limits ([a54ee5c](https://github.com/RentnerKev/RentnerPDF/commit/a54ee5cbe4ac0326fd15ece89a92ea28feb41b3d))
- describe the API as a release candidate and name its exported types ([702e88d](https://github.com/RentnerKev/RentnerPDF/commit/702e88d386b3d107f8bf0ca0a991b9c990569945))
- name only Babel for the dispose symbol fallback ([789c76d](https://github.com/RentnerKev/RentnerPDF/commit/789c76dcde731825f4177295b310b1643321f4a7))
- add the Phase 7 API review and the IR v1 proposal ([cc99771](https://github.com/RentnerKev/RentnerPDF/commit/cc997719054818b2453e488da07b5d2eaec9312f))
- fix stale platform statements and the list advice ([53bf9c5](https://github.com/RentnerKev/RentnerPDF/commit/53bf9c59ff9edbb13d9801602250111ef301078b))
- complete the usage guide, README and recipes for the release candidate ([99b33df](https://github.com/RentnerKev/RentnerPDF/commit/99b33df9bb015e2fe232cab3f260cb5c5f6fda24))
- add migration guides for pdfmake and PDFKit ([63bc1d0](https://github.com/RentnerKev/RentnerPDF/commit/63bc1d0cefa84d5548402a6a82da88e7706782a3))
- keep the line-break dictionaries on by default ([69e79fe](https://github.com/RentnerKev/RentnerPDF/commit/69e79fea7e58b3c259e8992ca661de207e0d2397))
- mark Phase 6 as complete ([dc0b8fb](https://github.com/RentnerKev/RentnerPDF/commit/dc0b8fb549355a60a5c775f206076df85bb8fbf2))
- record the Phase 7 security review ([ec1c0db](https://github.com/RentnerKev/RentnerPDF/commit/ec1c0dbba156b9b35bb32e0f3ff4e9fc7ac6768b))
- add the line-breaking corpus document, notices and Phase 6b docs ([2adbee3](https://github.com/RentnerKev/RentnerPDF/commit/2adbee34b3eb24569e561e6913ba8ec378d5be36))
- mark Phase 5 as complete ([0bd7660](https://github.com/RentnerKev/RentnerPDF/commit/0bd76600a63a4f4177117954192c209cff5645b1))
- describe S8's native path after the engine thread pool landed ([b86c96a](https://github.com/RentnerKev/RentnerPDF/commit/b86c96a8b1d22aa5d45c7ce6470e6664704d6c93))
- describe the native S8 path independently of the thread pool ([1a62e9b](https://github.com/RentnerKev/RentnerPDF/commit/1a62e9bbd37445da12695fad4eef13b92e2ba556))
- update the Disposable follow-up after the worker engine landed ([f2fb52c](https://github.com/RentnerKev/RentnerPDF/commit/f2fb52c245b4163e1b34d698b6d039e92aebffa5))
- give each moved-on browser preview item its own reason ([970fd55](https://github.com/RentnerKev/RentnerPDF/commit/970fd55709e66d6d61846ae60c511123d77574fd))
- document the browser preview helpers ([2240142](https://github.com/RentnerKev/RentnerPDF/commit/224014265abcb5471dc61024d1529b80b2fa4e2b))
- add the Linux addon sizes from the Platforms builds ([016aa2c](https://github.com/RentnerKev/RentnerPDF/commit/016aa2c0fa0dc8057639a0997770d3036c3552c3))
- record the Phase 4 binary-size measurements ([1c3b8ee](https://github.com/RentnerKev/RentnerPDF/commit/1c3b8eee385e24a8f6947f4c93abe1a4edbf7b95))
- mark Phase 3 as complete ([c3632b2](https://github.com/RentnerKev/RentnerPDF/commit/c3632b243d19722dd798d5f6d06860a48fd00a40))
- close the gaps from the Phase 3 exit test ([fd0a041](https://github.com/RentnerKev/RentnerPDF/commit/fd0a041c2a90d3d32d7208d2be4902055d11dc05))
- document engine threads, renderMany, streams, cancellation and limits ([a81adef](https://github.com/RentnerKev/RentnerPDF/commit/a81adefa10f800c6af4e3ff4c126c0d48716aacb))
- name the stacks and the Vite plugin in the README's recipe link ([261ccca](https://github.com/RentnerKev/RentnerPDF/commit/261ccca421d808d2d8fef1a4253d6a498bdf23f1))
- add framework recipes and record the D-23 decision ([fb4f752](https://github.com/RentnerKev/RentnerPDF/commit/fb4f752f6c7c2b916455570b0bf9966724825a18))
- note the cost of a themed engine ([2c13563](https://github.com/RentnerKev/RentnerPDF/commit/2c135638065c5deb2e533a34723d5d6a87820af0))
- record the S14 measurements ([55aa313](https://github.com/RentnerKev/RentnerPDF/commit/55aa313e2ccb353be8b8d900ba8b02c7ec4d587e))
- mark Phase 2 as complete ([bec64c8](https://github.com/RentnerKev/RentnerPDF/commit/bec64c8b9a7041dd8fa7122ea12929942f5b4f97))
- document the React integration ([aaf8b37](https://github.com/RentnerKev/RentnerPDF/commit/aaf8b373b18a1e0833e72a836fe7cf990619e82a))
- add the S4 and S12 measurements ([47e311f](https://github.com/RentnerKev/RentnerPDF/commit/47e311f20d7b1a89b4e360674b8614d669c3f688))
- list the table corpus document in the testing plan ([26faf24](https://github.com/RentnerKev/RentnerPDF/commit/26faf24bd4b25462a5a541fc8aec14ed8499310b))
- mark Phase 1 as complete ([6ae1f7f](https://github.com/RentnerKev/RentnerPDF/commit/6ae1f7f26e6e19c24715d78550e0199aaefacf2c))
- document graphics, navigation, the asset cache and letterheads ([6c9fd7a](https://github.com/RentnerKev/RentnerPDF/commit/6c9fd7a616ec5fc37397fe2027c5cf82f564b4f5))
- record images, the WASM backend and the WASI check ([8b0f35b](https://github.com/RentnerKev/RentnerPDF/commit/8b0f35b02d06fcbb4a12f2eb3aef39d106818000))
- **planning:** pass the phase 0 decision gate ([bc6b695](https://github.com/RentnerKev/RentnerPDF/commit/bc6b6958e6d9f6a047f311c5b7ccb12fb153f3f2))
- **planning:** record Spike E React integration results ([2a067cd](https://github.com/RentnerKev/RentnerPDF/commit/2a067cda07a63507ec4356e2c083de0889629d54))
- add spike F report for D-08 and D-22 ([8b4e9a6](https://github.com/RentnerKev/RentnerPDF/commit/8b4e9a65a8c31c8dde1b03558944e6e847f1c122))
- record text stack spike results ([743bc3e](https://github.com/RentnerKev/RentnerPDF/commit/743bc3eb7e46a23f3034375f5ffd1b350a43b11e))
- **planning:** add spike C boundary transfer results ([dd007a1](https://github.com/RentnerKev/RentnerPDF/commit/dd007a1be0d8b3ce05d1da48bd773ad97e3b6018))
- add repository banners and clarify zizmor exceptions ([36e7e35](https://github.com/RentnerKev/RentnerPDF/commit/36e7e358c03ee5747426f41047ae2d5ee2c2429f))

### 🎨 Style

- apply automatic formatting ([669c243](https://github.com/RentnerKev/RentnerPDF/commit/669c243c6ec71b33474f377333401ccdd39c16da))
- apply automatic formatting ([c3a551b](https://github.com/RentnerKev/RentnerPDF/commit/c3a551bf37319252303676008f50304ef253ace1))
- apply automatic formatting ([9b61e74](https://github.com/RentnerKev/RentnerPDF/commit/9b61e741d7c59ea44568a02fba5c8194627c60db))
- apply automatic formatting ([1fefbcb](https://github.com/RentnerKev/RentnerPDF/commit/1fefbcb9e9a740897986d1b5053fd43e360c8eb1))
- format the layout changes ([36af094](https://github.com/RentnerKev/RentnerPDF/commit/36af09491cb2ca2ea930ba5b38a27c1b6c51b1f5))
- apply automatic formatting ([52116bc](https://github.com/RentnerKev/RentnerPDF/commit/52116bc1d15ba73386a7489f16cce9042220eaa3))
- format the snippet test ([de1b896](https://github.com/RentnerKev/RentnerPDF/commit/de1b896f4b04051ce876cac6fd236b1d3f874387))
- apply automatic formatting ([da78224](https://github.com/RentnerKev/RentnerPDF/commit/da78224e4c31e323fbf031037ccb680d2030a29a))
- apply automatic formatting ([2f7fbb3](https://github.com/RentnerKev/RentnerPDF/commit/2f7fbb3a72f90d5ccc2dc0aa2a7a27aa3e20d7ae))

### ✅ Tests

- fuzz SVG, image, letterhead, font, theme, channel and fields ([8a73c00](https://github.com/RentnerKev/RentnerPDF/commit/8a73c00df65596aafe99499beb1cdc1acf329e26))
- pass no document language explicitly in the TypeScript warning test ([1f26030](https://github.com/RentnerKev/RentnerPDF/commit/1f26030f33e9657b953694de9b8fc60fbccae2b8))
- cover hyphenation, justification and total-fit breaking ([ad927ac](https://github.com/RentnerKev/RentnerPDF/commit/ad927acd4416c286f9ea83b23f2c83dfa00809fa))
- cover tagging in TypeScript and document tagged PDF ([30215fe](https://github.com/RentnerKev/RentnerPDF/commit/30215fed0a22da54f145590cf9a39813bc2172f2))
- validate PDF/A-3b and ZUGFeRD output with veraPDF and Mustang ([8b6412d](https://github.com/RentnerKev/RentnerPDF/commit/8b6412d210193fa754cacf823c8a38fc873bc431))
- cover scripts, fallback, variable fonts and dir; document Phase 6a ([c9e784e](https://github.com/RentnerKev/RentnerPDF/commit/c9e784e1a9f45cdbcff6631cba55d3782487e1ee))
- add the S6 typography corpus with a text round trip ([58b48b6](https://github.com/RentnerKev/RentnerPDF/commit/58b48b6493564fb6638d08eca8fc51782baee422))
- leave the S9 concurrency check to its own fix ([69002d9](https://github.com/RentnerKev/RentnerPDF/commit/69002d95c79d00a8c4d8d7a03c0d3d0549a4847d))
- remove timing races from the engine concurrency checks ([f76d26b](https://github.com/RentnerKev/RentnerPDF/commit/f76d26b1d513c6e241b02b6133a75bdc84388f9f))
- make the React timeout cancellation test independent of machine speed ([0871425](https://github.com/RentnerKev/RentnerPDF/commit/0871425e3799b0ab95cbdfeb954794b8393688b8))
- check that renders overlap instead of timing them in the S9 check ([1d3ed6c](https://github.com/RentnerKev/RentnerPDF/commit/1d3ed6c3eaad300998abf01e6284b75a325dd877))
- allow expect in the run cache unit tests like the other colocated tests ([a7a932f](https://github.com/RentnerKev/RentnerPDF/commit/a7a932f8dc7f94c37fd0fdc2174bc9af9e34be8b))
- print page x of y in the S2 invoice of every library ([e67104d](https://github.com/RentnerKev/RentnerPDF/commit/e67104d79309db14635312032c10b6bb27cb042b))
- list the corpus invoice items in a table ([3fdff57](https://github.com/RentnerKev/RentnerPDF/commit/3fdff5737c1b8551438d08c4003199420d6ddb06))
- check the framework integration with a TanStack Start fixture ([8554c9b](https://github.com/RentnerKev/RentnerPDF/commit/8554c9bb4982cfecd5161d439fd55424422c6d0f))
- keep the table type and JSX tests lint-clean ([d233e83](https://github.com/RentnerKev/RentnerPDF/commit/d233e83f8d54d4456494eb169dcaccc0629623fb))
- add graphics and navigation documents to the output corpus ([11f8756](https://github.com/RentnerKev/RentnerPDF/commit/11f8756705088e5d72f649a8d5ad238ba9f68d1c))
- add images to the output corpus ([f4426e9](https://github.com/RentnerKev/RentnerPDF/commit/f4426e9d99d5e74e08e7b9fd45fa3f3c7feeff01))
- add the Phase 1 output corpus with snapshot, visual and determinism suites ([5a6eb5d](https://github.com/RentnerKev/RentnerPDF/commit/5a6eb5d163a328ded2966920d0e3c95c277e297e))

### 🧹 Chores

- reconcile SVG converter with main ([a3dd165](https://github.com/RentnerKev/RentnerPDF/commit/a3dd16591936f2fd69d617fbd34f5366c0364cc1))
- sync security budgets with main ([1e7f327](https://github.com/RentnerKev/RentnerPDF/commit/1e7f32702da806f94c74c29a3ceca27aeeb4ce18))
- **ci:** sync Dependabot Cargo lockfiles ([3b4b469](https://github.com/RentnerKev/RentnerPDF/commit/3b4b4698b6462517796951b6a6171d953447afe2))
- reconcile security budgets with main ([07d3d01](https://github.com/RentnerKev/RentnerPDF/commit/07d3d014f8f79e43a0896609a44791a12cc98033))
- merge main after the dependency refactor ([f72c327](https://github.com/RentnerKev/RentnerPDF/commit/f72c327875461c273e199ce9a1d9bfc11c946ffd))
- merge main into feat/api-decisions ([7eb68e5](https://github.com/RentnerKev/RentnerPDF/commit/7eb68e5d77d8b777732d771b3dca753b07907c1f))
- tighten binary size budgets ([90295bd](https://github.com/RentnerKev/RentnerPDF/commit/90295bd6cc13817512a1fa33989d6cc041501334))
- sync imagesize 0.15 into the oracle and fuzz lockfiles ([1d54c55](https://github.com/RentnerKev/RentnerPDF/commit/1d54c5597c5c81f8381ba558c818b3a7c4dc87a3))
- prepare for oxlint 1.96 and pin fearless_simd to vello_cpu's version ([0673082](https://github.com/RentnerKev/RentnerPDF/commit/067308289e7175f2ea0e9c1fd4a06d9d38087ff6))
- lock the SVG check's dependencies in the text oracle ([9fc2ade](https://github.com/RentnerKev/RentnerPDF/commit/9fc2ade57609b651ae402ba4a9edee716fc6ce17))
- merge origin/main into feat/security-hardening ([c7ceffb](https://github.com/RentnerKev/RentnerPDF/commit/c7ceffb40b2e6978de46f7a87ae6c9b6ae350292))
- merge origin/main into docs/release-candidate ([03b16e2](https://github.com/RentnerKev/RentnerPDF/commit/03b16e242549ff5be79816ef73566a8c00829085))
- merge origin/main into feat/api-review ([dd59611](https://github.com/RentnerKev/RentnerPDF/commit/dd59611ea4359ab4a4e2ef564ab8f8d1cfb6443c))
- drop the macOS targets and all Apple runners ([13274ae](https://github.com/RentnerKev/RentnerPDF/commit/13274ae814988c89ac80b062505f09295f58e575))
- **benchmarks:** add the phase 0 benchmark harness ([bc488c8](https://github.com/RentnerKev/RentnerPDF/commit/bc488c8b0b88fbaacd8e9454ccc449dfb6fe6126))
- merge main into feat/spike-boundary-transfer ([a0ef719](https://github.com/RentnerKev/RentnerPDF/commit/a0ef71925c448155e3473e067f169e927523273f))
- merge main into feat/spike-react-integration ([9ed8a76](https://github.com/RentnerKev/RentnerPDF/commit/9ed8a76cf18822d0a79108be4245d01fdda6f7f5))
- bootstrap repository foundation ([4e30e3a](https://github.com/RentnerKev/RentnerPDF/commit/4e30e3adfe18263c62b62f67dcb0a61106dbdfd6))

### Other

- pause before the weekly usage limit (own bidi, hyphenation and image headers) ([9c2d0c9](https://github.com/RentnerKev/RentnerPDF/commit/9c2d0c9d5b66b3d1500b86d4d526306d66477ed1))
- pause before the weekly usage limit (security budgets) ([baf7615](https://github.com/RentnerKev/RentnerPDF/commit/baf7615707162bd7be776a4d9fe1297bc0740325))
- pause before the weekly usage limit (own SVG converter) ([1e54052](https://github.com/RentnerKev/RentnerPDF/commit/1e540527ddd1a16924075c32f64fbf0c25f31202))
