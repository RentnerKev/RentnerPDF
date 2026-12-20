import { expect, test, type Page } from '@playwright/test'
import {
    button,
    canvas,
    choose,
    download,
    pdfFromObjects,
    stream,
} from './viewer-helpers.ts'

// Other prefixes than usual, character references, a comment and CDATA.
const invoice = `<?xml version="1.0" encoding="UTF-8"?>
<!-- Synthetic invoice -->
<i:CrossIndustryInvoice xmlns:i="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:u="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">
<i:ExchangedDocumentContext><a:GuidelineSpecifiedDocumentContextParameter><a:ID>urn:factur-x.eu:1p0:basicwl</a:ID></a:GuidelineSpecifiedDocumentContextParameter></i:ExchangedDocumentContext>
<i:ExchangedDocument><a:ID>CN-2026-0007</a:ID><a:TypeCode>381</a:TypeCode><a:IssueDateTime><u:DateTimeString format="102">20261217</u:DateTimeString></a:IssueDateTime></i:ExchangedDocument>
<i:SupplyChainTradeTransaction>
<a:ApplicableHeaderTradeAgreement>
<a:SellerTradeParty><a:Name>M&#xFC;ller &amp; Partner</a:Name><a:PostalTradeAddress><a:PostcodeCode>12345</a:PostcodeCode><a:CityName>Musterstadt</a:CityName><a:CountryID>DE</a:CountryID></a:PostalTradeAddress></a:SellerTradeParty>
<a:BuyerTradeParty><a:Name><![CDATA[Beispiel <AG>]]></a:Name></a:BuyerTradeParty>
</a:ApplicableHeaderTradeAgreement>
<a:ApplicableHeaderTradeDelivery/>
<a:ApplicableHeaderTradeSettlement><a:InvoiceCurrencyCode>EUR</a:InvoiceCurrencyCode><a:SpecifiedTradeSettlementHeaderMonetarySummation><a:TaxBasisTotalAmount>100.00</a:TaxBasisTotalAmount><a:TaxTotalAmount currencyID="EUR">19.00</a:TaxTotalAmount><a:GrandTotalAmount>119.00</a:GrandTotalAmount><a:DuePayableAmount>119.00</a:DuePayableAmount></a:SpecifiedTradeSettlementHeaderMonetarySummation></a:ApplicableHeaderTradeSettlement>
</i:SupplyChainTradeTransaction>
</i:CrossIndustryInvoice>`

/** A PDF with one empty page and, if given, the XML of an invoice. */
const pdfWith = (xml?: string): Buffer =>
    pdfFromObjects([
        `<< /Type /Catalog /Pages 2 0 R ${xml === undefined ? '' : '/Names << /EmbeddedFiles << /Names [(factur-x.xml) 4 0 R] >> >> /AF [4 0 R]'} >>`,
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>',
        '<< /Type /Filespec /F (factur-x.xml) /UF (factur-x.xml) /AFRelationship /Alternative /EF << /F 5 0 R >> >>',
        stream(xml ?? ''),
    ])

/** The WebAssembly invoice reader as Vite emits it. */
const invoiceReader = /\/rentnerpdf_invoice-[\w-]+\.wasm$/

const panel = (page: Page) => page.getByRole('region', { name: 'Invoice data' })

async function open(page: Page, pdf: Buffer) {
    await page.goto('/viewer.html?mode=sources&toolbar=invoice')
    await choose(page, pdf)
    await expect(canvas(page, 1)).toBeVisible()
    await button(page, 'Toggle sidebar').click()
    await button(page, 'Invoice').click()
}

test('shows the invoice data beside the page and saves the original XML', async ({
    page,
}) => {
    const requests: string[] = []
    await open(page, pdfWith(invoice))
    page.on('request', (request) => requests.push(request.url()))
    const rows = panel(page).locator('dl > div')
    await expect(rows).toHaveText([
        'Invoice numberCN-2026-0007',
        'Document typeCredit note',
        'Issue date2026-12-17',
        'SellerMüller & Partner12345 MusterstadtDE',
        'BuyerBeispiel <AG>',
        'CurrencyEUR',
        'Total without VAT100.00 EUR',
        'VAT19.00 EUR',
        'Total with VAT119.00 EUR',
        'Amount due119.00 EUR',
        'ProfileBASIC WL',
    ])
    await expect(canvas(page, 1)).toBeVisible()
    expect((await download(page, 'Download XML')).toString()).toBe(invoice)
    // The tab loads the invoice reader on first use; the XML never leaves the page.
    expect(
        requests.filter(
            (url) =>
                !url.startsWith('blob:') &&
                !invoiceReader.test(new URL(url).pathname),
        ),
    ).toEqual([])
})

test('reads the invoice data in the worker where the page may not compile WebAssembly', async ({
    page,
    browserName,
}) => {
    // Firefox refuses the compiled PDF engine that the worker hands back to
    // such a page ("Cannot read PDF viewer reply"), so no PDF opens there.
    test.skip(
        browserName === 'firefox',
        'Firefox pages without wasm-unsafe-eval cannot receive the engine module',
    )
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
    await open(page, pdfWith(invoice))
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
    await expect(panel(page).locator('dl > div').first()).toHaveText(
        'Invoice numberCN-2026-0007',
    )
    expect((await download(page, 'Download XML')).toString()).toBe(invoice)
})

test('says what is wrong with other files', async ({ page }) => {
    await open(page, pdfWith())
    const status = panel(page).getByRole('status')
    await expect(status).toHaveText('This PDF contains no invoice data.')
    await expect(button(page, 'Download XML')).toHaveCount(0)

    await choose(
        page,
        pdfWith(
            '<r:CrossIndustryDocument xmlns:r="urn:ferd:CrossIndustryDocument:invoice:1p0"/>',
        ),
    )
    await expect(status).toHaveText(
        'The viewer cannot show this kind of invoice data.',
    )
    await expect(button(page, 'Download XML')).toBeVisible()

    const damaged = invoice.replace('</i:ExchangedDocument>', '')
    await choose(page, pdfWith(damaged))
    await expect(status).toHaveText('The invoice data of this PDF is damaged.')
    expect((await download(page, 'Download XML')).toString()).toBe(damaged)

    await choose(page, pdfWith(invoice))
    await expect(panel(page)).toContainText('CN-2026-0007')
})
