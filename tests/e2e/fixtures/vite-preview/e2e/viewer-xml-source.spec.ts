import { createHash } from 'node:crypto'
import { buffer } from 'node:stream/consumers'
import { expect, test, type Download, type Page } from '@playwright/test'
import {
    button,
    canvas,
    choose,
    download,
    embeddedBytes,
    embeddedText,
    pdfFromObjects,
    saveFile,
} from './viewer-helpers.ts'

const cii =
    'xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100"'

/** An XRechnung in CII syntax, as an invoice or a credit note. */
function ciiInvoice(number: string, type: '380' | '381') {
    return `<?xml version="1.0" encoding="UTF-8"?>
<rsm:CrossIndustryInvoice ${cii}>
<rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter><ram:ID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</ram:ID></ram:GuidelineSpecifiedDocumentContextParameter></rsm:ExchangedDocumentContext>
<rsm:ExchangedDocument><ram:ID>${number}</ram:ID><ram:TypeCode>${type}</ram:TypeCode><ram:IssueDateTime><udt:DateTimeString format="102">20261220</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument>
<rsm:SupplyChainTradeTransaction>
<ram:ApplicableHeaderTradeAgreement><ram:BuyerReference>04011000-12345-34</ram:BuyerReference><ram:SellerTradeParty><ram:Name>Example Seller GmbH</ram:Name></ram:SellerTradeParty><ram:BuyerTradeParty><ram:Name>Example Buyer AG</ram:Name></ram:BuyerTradeParty></ram:ApplicableHeaderTradeAgreement>
<ram:ApplicableHeaderTradeDelivery/>
<ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode><ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:TaxBasisTotalAmount>100.00</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID="EUR">19.00</ram:TaxTotalAmount><ram:GrandTotalAmount>119.00</ram:GrandTotalAmount><ram:DuePayableAmount>119.00</ram:DuePayableAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation></ram:ApplicableHeaderTradeSettlement>
</rsm:SupplyChainTradeTransaction>
</rsm:CrossIndustryInvoice>`
}

/** An XRechnung in UBL syntax, as an invoice or a credit note. */
function ublInvoice(number: string, root: 'Invoice' | 'CreditNote') {
    return `<?xml version="1.0" encoding="UTF-8"?>
<${root} xmlns="urn:oasis:names:specification:ubl:schema:xsd:${root}-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
<cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID>
<cbc:ID>${number}</cbc:ID>
<cbc:IssueDate>2026-12-20</cbc:IssueDate>
<cbc:${root}TypeCode>${root === 'Invoice' ? '380' : '381'}</cbc:${root}TypeCode>
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
<cac:AccountingSupplierParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>Example Seller GmbH</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingSupplierParty>
<cac:AccountingCustomerParty><cac:Party><cac:PartyLegalEntity><cbc:RegistrationName>Example Buyer AG</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingCustomerParty>
<cac:LegalMonetaryTotal><cbc:TaxExclusiveAmount currencyID="EUR">100.00</cbc:TaxExclusiveAmount><cbc:PayableAmount currencyID="EUR">119.00</cbc:PayableAmount></cac:LegalMonetaryTotal>
</${root}>`
}

/** An XRechnung in UBL syntax that embeds a file. */
const supportedInvoice = ublInvoice('RE-2026-0103', 'Invoice').replace(
    '<cac:AccountingSupplierParty>',
    `<cac:AdditionalDocumentReference><cbc:ID>DOC-1</cbc:ID><cac:Attachment><cbc:EmbeddedDocumentBinaryObject mimeCode="image/png" filename="Delivery note">${embeddedText}</cbc:EmbeddedDocumentBinaryObject></cac:Attachment></cac:AdditionalDocumentReference>
$&`,
)

/** A PDF with one empty page. */
const pdf = pdfFromObjects([
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>',
])

/** The WebAssembly invoice reader as Vite emits it. */
const invoiceReader = /\/rentnerpdf_invoice-[\w-]+\.wasm$/
/** The PDF engine: the worker script, its WebAssembly modules and fonts. */
const pdfEngine = /\/rentnerpdf_(?!invoice)|\.(?:ttf|pfb)$/
/** The modules that read and draw a PDF, apart from the PDF writer. */
const pdfReader = /\/rentnerpdf_viewer(?:_layout)?-[\w-]+\.wasm$/

function panel(page: Page) {
    return page.getByRole('region', { name: 'Invoice data' })
}
function fields(page: Page) {
    return panel(page).locator('dl').first().locator(':scope > div')
}
/** The verdict of the validation. */
function verdict(page: Page) {
    return panel(page)
        .locator('section')
        .filter({
            has: page.getByRole('heading', { level: 3, name: 'Validation' }),
        })
        .getByRole('status')
}

/** What the page loads and starts from here on. */
function watch(page: Page) {
    const requests: string[] = []
    const workers: string[] = []
    page.on('request', (request) => {
        const url = new URL(request.url())
        if (url.protocol !== 'blob:') requests.push(url.pathname)
    })
    page.on('worker', (worker) => workers.push(worker.url()))
    return {
        workers,
        engine: () => requests.filter((path) => pdfEngine.test(path)),
        readers: () => requests.filter((path) => invoiceReader.test(path)),
    }
}

async function openSources(page: Page, query = '') {
    await page.goto(`/viewer.html?mode=sources${query}`)
    await expect(page.getByText('Choose a PDF.')).toBeVisible()
}

test('shows an XRechnung file as the invoice and loads only its reader', async ({
    page,
}) => {
    await openSources(page)
    const loaded = watch(page)
    // The file input names it source.pdf with the PDF type.
    const xml = ciiInvoice('RE-2026-0042', '380')
    await choose(page, Buffer.from(xml))
    await expect(fields(page).first()).toHaveText('Invoice numberRE-2026-0042')
    await expect(fields(page).nth(1)).toHaveText('Document typeInvoice (380)')
    await expect(panel(page).getByRole('heading', { level: 3 })).toHaveText([
        'Validation',
        'Document',
        'Parties',
        'References',
        'Totals',
    ])
    // The page validates with the same copy of the reader.
    await expect(verdict(page)).toHaveText('Invalid: 15 errors.')
    // Without pages, the toolbar keeps fullscreen and the theme.
    await expect(
        page.getByRole('group', { name: 'PDF toolbar' }).getByRole('button'),
    ).toHaveText(['Fullscreen'])
    await expect(page.getByRole('combobox', { name: 'Theme' })).toBeVisible()
    for (const name of [
        'Toggle sidebar',
        'Next page',
        'Zoom in',
        'Search PDF',
        'Print PDF',
    ])
        // eslint-disable-next-line no-await-in-loop -- One control after another.
        await expect(button(page, name)).toHaveCount(0)
    // Only the invoice offers a PDF.
    await expect(button(page, 'Download PDF')).toHaveAttribute(
        'data-pdf-part',
        'button downloadInvoicePdfButton',
    )
    await expect(page.getByRole('region', { name: 'PDF pages' })).toBeHidden()
    expect((await download(page, 'Download XML')).toString()).toBe(xml)

    expect(loaded.workers).toEqual([])
    expect(loaded.engine()).toEqual([])
    expect(loaded.readers()).toHaveLength(1)
})

test('shows UBL invoices and CII and UBL credit notes', async ({ page }) => {
    await openSources(page)
    const loaded = watch(page)
    for (const [xml, number, type, syntax] of [
        [
            ublInvoice('RE-2026-0100', 'Invoice'),
            'RE-2026-0100',
            'Invoice (380)',
            'UBL invoice',
        ],
        [
            ublInvoice('CN-2026-0010', 'CreditNote'),
            'CN-2026-0010',
            'Credit note (381)',
            'UBL credit note',
        ],
        [
            ciiInvoice('CN-2026-0011', '381'),
            'CN-2026-0011',
            'Credit note (381)',
            'Cross Industry Invoice (CII)',
        ],
    ] as const) {
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        await choose(page, Buffer.from(xml))
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        await expect(fields(page)).toContainText([
            `Invoice number${number}`,
            `Document type${type}`,
            `Syntax${syntax}`,
        ])
    }
    expect(loaded.workers).toEqual([])
    expect(loaded.engine()).toEqual([])
})

test('saves the files that an XRechnung file embeds', async ({ page }) => {
    await openSources(page)
    const loaded = watch(page)
    await choose(page, Buffer.from(supportedInvoice))
    // Its type gives the name an extension.
    expect(
        await saveFile(page, () =>
            button(page, 'Download Delivery note.png').click(),
        ),
    ).toEqual({ name: 'Delivery note.png', bytes: embeddedBytes })
    await expect(page.getByTestId('viewer-error')).toBeEmpty()
    expect(loaded.workers).toEqual([])
    expect(loaded.engine()).toEqual([])
})

test('recognizes XML from a URL by its content and names the saved file', async ({
    page,
}) => {
    const xml = ublInvoice('RE-2026-0101', 'Invoice')
    await page.route('**/api/invoices/101', (route) =>
        route.fulfill({
            body: xml,
            contentType: 'application/octet-stream',
        }),
    )
    // The engine and the worker start before the response tells what the file
    // is.
    await page.route(pdfReader, () => {})
    const stopped: string[] = []
    page.on('requestfailed', (request) => stopped.push(request.url()))
    await openSources(page, '&fileName=RE-2026-0101')
    const loaded = watch(page)
    let closed = 0
    page.on('worker', (worker) => worker.on('close', () => closed++))
    await page.evaluate(() => window.openViewerSource('/api/invoices/101'))
    await expect(fields(page).first()).toHaveText('Invoice numberRE-2026-0101')
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Download XML').click(),
    ])
    expect(file.suggestedFilename()).toBe('RE-2026-0101.xml')
    // Firefox reports no worker that ends before its script has run.
    expect(loaded.workers.length).toBeLessThanOrEqual(1)
    await expect.poll(() => closed).toBe(loaded.workers.length)
    expect(loaded.engine().filter((path) => pdfReader.test(path))).toHaveLength(
        1,
    )
    expect(stopped.filter((url) => pdfReader.test(url))).toHaveLength(1)
})

/** Saves the report of the validation: its name and its JSON. */
async function downloadReport(page: Page) {
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Download report').click(),
    ])
    return {
        name: file.suggestedFilename(),
        report: JSON.parse(
            (await buffer(await file.createReadStream())).toString(),
        ) as Record<string, unknown>,
    }
}

/** Saves the PDF of the invoice; the download names it. */
async function downloadPdf(page: Page): Promise<[Download, Buffer]> {
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Download PDF').click(),
    ])
    return [file, await buffer(await file.createReadStream())]
}

test('saves the invoice as a PDF that the PDF engine writes in a worker', async ({
    page,
}) => {
    await openSources(page, '&fileName=RE-2026-0042')
    const loaded = watch(page)
    let closed = 0
    page.on('worker', (worker) => worker.on('close', () => closed++))
    const xml = ciiInvoice('RE-2026-0042', '380')
    await choose(page, Buffer.from(xml))
    await expect(fields(page).first()).toHaveText('Invoice numberRE-2026-0042')
    await expect(button(page, 'Download PDF')).toBeEnabled()
    // The button alone loads nothing of the PDF engine.
    expect(loaded.workers).toEqual([])
    expect(loaded.engine()).toEqual([])

    // The report of the validation is named after the file, and needs no
    // PDF engine either.
    await expect(verdict(page)).toHaveText('Invalid: 15 errors.')
    const { name, report } = await downloadReport(page)
    expect(name).toBe('RE-2026-0042-validation.json')
    expect(report).toMatchObject({
        file: {
            name: 'RE-2026-0042.xml',
            sha256: createHash('sha256').update(xml, 'utf8').digest('hex'),
        },
        status: 'invalid',
        profile: 'XRECHNUNG',
        errors: 15,
    })
    expect(loaded.workers).toEqual([])
    expect(loaded.engine()).toEqual([])

    const [file, saved] = await downloadPdf(page)
    expect(file.suggestedFilename()).toBe('RE-2026-0042.pdf')
    expect(saved.subarray(0, 5).toString('latin1')).toBe('%PDF-')
    // A worker of its own writes the PDF and ends; nothing reads a PDF.
    expect(loaded.workers).toHaveLength(1)
    await expect.poll(() => closed).toBe(1)
    expect(loaded.engine()).toContainEqual(
        expect.stringMatching(/\/rentnerpdf_viewer-[\w-]+\.js$/),
    )
    expect(loaded.engine().filter((path) => pdfReader.test(path))).toEqual([])
    await expect(button(page, 'Download PDF')).toBeEnabled()

    // A view of the XML, not an electronic invoice.
    const written = await page.evaluate(
        async (data) => {
            const opened = await window.openViewerCore(new Uint8Array(data))
            try {
                const { text } = await opened.getPageContent(0)
                return {
                    invoice: (await opened.getInvoiceFile()) ?? null,
                    text: text.map((run) => run.text).join(' '),
                }
            } finally {
                opened.close()
            }
        },
        [...saved],
    )
    expect(written.invoice).toBeNull()
    expect(written.text).toContain('RE-2026-0042.xml')
    expect(written.text).toContain('RE-2026-0042')
})

test('writes the PDF of an invoice in the language of the viewer', async ({
    page,
}) => {
    await openSources(page, '&fileName=RE-2026-0042&language=de')
    await choose(page, Buffer.from(ciiInvoice('RE-2026-0042', '380')))
    const data = page.getByRole('region', { name: 'Rechnungsdaten' })
    await expect(data.locator('dl').first().locator(':scope > div')).toHaveText(
        [
            'RechnungsnummerRE-2026-0042',
            'DokumentartRechnung (380)',
            'Rechnungsdatum20.12.2026',
            'WährungEuro (EUR)',
            'ProfilXRECHNUNG',
            'SyntaxCross Industry Invoice (CII)',
        ],
    )
    await expect(button(page, 'XML herunterladen')).toBeVisible()
    const saved = await download(page, 'PDF herunterladen')
    const text = await page.evaluate(
        async (bytes) => {
            const opened = await window.openViewerCore(new Uint8Array(bytes))
            try {
                const content = await opened.getPageContent(0)
                return content.text.map((run) => run.text).join(' ')
            } finally {
                opened.close()
            }
        },
        [...saved],
    )
    expect(text).toContain('Rechnungsdatum 20.12.2026')
    expect(text).toContain('Zahlbetrag')
    expect(text).toContain('119,00')
    expect(text).not.toContain('Amount due')
})

/** Holds the response to `path` until the test releases it. */
async function holdResponse(page: Page, path: string, body: string | Buffer) {
    let release: (() => void) | undefined
    const pending = new Promise<void>((resolve) => {
        release = resolve
    })
    await page.route(
        (url) => url.pathname === path,
        async (route) => {
            await pending
            await route.fulfill({ body, contentType: 'application/pdf' })
        },
    )
    return () => release?.()
}

test('starts the engine and the worker while a URL that names no PDF is pending', async ({
    page,
}) => {
    const release = await holdResponse(page, '/api/documents/7', pdf)
    await openSources(page)
    const loaded = watch(page)
    await Promise.all([
        page.waitForRequest('**/api/documents/7'),
        page.evaluate(() => window.openViewerSource('/api/documents/7')),
    ])
    await expect
        .poll(() => loaded.engine().filter((path) => pdfReader.test(path)))
        .toHaveLength(1)
    await expect.poll(() => loaded.workers).toHaveLength(1)
    release()
    await expect(canvas(page, 1)).toBeVisible()
    expect(loaded.workers).toHaveLength(1)
})

test('stops the PDF engine that a URL named .pdf started for XML', async ({
    page,
}) => {
    const path = '/invoices/RE-2026-0102.PDF'
    const release = await holdResponse(
        page,
        path,
        ciiInvoice('RE-2026-0102', '380'),
    )
    await openSources(page)
    const loaded = watch(page)
    let closed = 0
    page.on('worker', (worker) => worker.on('close', () => closed++))
    // The path decides when the engine starts, not its query.
    await page.evaluate(
        (url) => window.openViewerSource(url),
        `${path}?copy=1#page=2`,
    )
    await expect.poll(() => loaded.workers.length).toBe(1)
    expect(closed).toBe(0)
    release()
    // The first bytes decide what the viewer shows.
    await expect(fields(page).first()).toHaveText('Invoice numberRE-2026-0102')
    await expect.poll(() => closed).toBe(1)
    expect(loaded.readers()).toHaveLength(1)

    await choose(page, pdf)
    await expect(canvas(page, 1)).toBeVisible()
})

test('says what is wrong with other XML and opens the next PDF', async ({
    page,
}) => {
    await openSources(page)
    const status = panel(page).getByRole('status')
    for (const [xml, message] of [
        [
            '<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg"/>',
            'This XML file contains no invoice that the viewer can show.',
        ],
        [
            '<r:CrossIndustryDocument xmlns:r="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
            'This XML file contains no invoice that the viewer can show.',
        ],
        [
            ciiInvoice('RE-1', '380').replace('</rsm:ExchangedDocument>', ''),
            'This XML file is damaged.',
        ],
        [
            '<?xml version="1.0" encoding="Shift_JIS"?><Invoice/>',
            'This XML file uses the encoding Shift_JIS, which is not supported.',
        ],
    ] as const) {
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        await choose(page, Buffer.from(xml))
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        await expect(status).toHaveText(message)
        // eslint-disable-next-line no-await-in-loop -- One file after another.
        expect((await download(page, 'Download XML')).toString()).toBe(xml)
    }

    await choose(page, pdf)
    await expect(canvas(page, 1)).toBeVisible()
    await expect(panel(page)).toHaveCount(0)
    await expect(button(page, 'Toggle sidebar')).toBeVisible()
})

test('reads in a worker of its own where the page may not compile WebAssembly', async ({
    page,
}) => {
    // A policy without 'wasm-unsafe-eval' for the page. The worker script
    // comes with no policy of its own, so the worker may compile.
    await page.route(
        ({ pathname }) => pathname === '/viewer.html',
        async (route) => {
            const response = await route.fetch()
            await route.fulfill({
                response,
                headers: {
                    ...response.headers(),
                    'content-security-policy': "script-src 'self'",
                },
            })
        },
    )
    await openSources(page)
    expect(
        await page.evaluate(() =>
            WebAssembly.compile(
                new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]),
            ).then(
                () => 'compiled',
                (error: unknown) => (error as Error).name,
            ),
        ),
    ).toBe('CompileError')
    const loaded = watch(page)
    const xml = ublInvoice('RE-2026-0102', 'Invoice')
    await choose(page, Buffer.from(xml))
    await expect(fields(page).first()).toHaveText('Invoice numberRE-2026-0102')
    expect((await download(page, 'Download XML')).toString()).toBe(xml)
    // One worker reads and another validates; they load the invoice reader,
    // not the PDF engine.
    await expect(verdict(page)).toHaveText('Invalid: 19 errors.')
    expect(loaded.workers).toHaveLength(2)
    // The page saves the report of the worker's result.
    expect((await downloadReport(page)).report).toMatchObject({
        status: 'invalid',
        errors: 19,
    })
    expect(loaded.workers).toHaveLength(2)
    expect(loaded.engine().filter((path) => !path.endsWith('.js'))).toEqual([])

    // Another worker writes the PDF, and the page gets only the file.
    const [, saved] = await downloadPdf(page)
    expect(saved.subarray(0, 5).toString('latin1')).toBe('%PDF-')
    expect(loaded.workers).toHaveLength(3)
    expect(loaded.engine().filter((path) => pdfReader.test(path))).toEqual([])

    // The page itself decodes and saves the embedded files.
    await choose(page, Buffer.from(supportedInvoice))
    expect(
        await saveFile(page, () =>
            button(page, 'Download Delivery note.png').click(),
        ),
    ).toEqual({ name: 'Delivery note.png', bytes: embeddedBytes })
})
