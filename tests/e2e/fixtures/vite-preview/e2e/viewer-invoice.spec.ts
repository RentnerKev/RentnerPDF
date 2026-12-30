import { createHash } from 'node:crypto'
import { buffer } from 'node:stream/consumers'
import { expect, test, type Locator, type Page } from '@playwright/test'
import {
    button,
    canvas,
    choose,
    download,
    embeddedBytes,
    embeddedText,
    pdfFromObjects,
    saveFile,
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

// A UBL credit note with a line item, an allowance and payment details.
const creditNote = `<?xml version="1.0" encoding="UTF-8"?>
<CreditNote xmlns="urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
<cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID>
<cbc:ID>CN-2026-0010</cbc:ID>
<cbc:IssueDate>2026-12-18</cbc:IssueDate>
<cbc:CreditNoteTypeCode>381</cbc:CreditNoteTypeCode>
<cbc:Note>Credit for the returned goods.</cbc:Note>
<cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
<cbc:BuyerReference>04011000-12345-34</cbc:BuyerReference>
<cac:AccountingSupplierParty><cac:Party><cac:PostalAddress><cbc:CityName>Berlin</cbc:CityName><cbc:PostalZone>10115</cbc:PostalZone><cac:Country><cbc:IdentificationCode>DE</cbc:IdentificationCode></cac:Country></cac:PostalAddress><cac:PartyLegalEntity><cbc:RegistrationName>Example Seller GmbH</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingSupplierParty>
<cac:AccountingCustomerParty><cac:Party><cac:PostalAddress><cbc:CityName>Vienna</cbc:CityName><cbc:PostalZone>1010</cbc:PostalZone><cac:Country><cbc:IdentificationCode>AT</cbc:IdentificationCode></cac:Country></cac:PostalAddress><cac:PartyLegalEntity><cbc:RegistrationName>Example Buyer GmbH</cbc:RegistrationName></cac:PartyLegalEntity></cac:Party></cac:AccountingCustomerParty>
<cac:PaymentMeans><cbc:PaymentMeansCode>58</cbc:PaymentMeansCode><cac:PayeeFinancialAccount><cbc:ID>DE02120300000000202051</cbc:ID></cac:PayeeFinancialAccount></cac:PaymentMeans>
<cac:AllowanceCharge><cbc:ChargeIndicator>false</cbc:ChargeIndicator><cbc:AllowanceChargeReason>Loyalty discount</cbc:AllowanceChargeReason><cbc:Amount currencyID="EUR">10.00</cbc:Amount><cac:TaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>19</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory></cac:AllowanceCharge>
<cac:TaxTotal><cbc:TaxAmount currencyID="EUR">17.10</cbc:TaxAmount><cac:TaxSubtotal><cbc:TaxableAmount currencyID="EUR">90.00</cbc:TaxableAmount><cbc:TaxAmount currencyID="EUR">17.10</cbc:TaxAmount><cac:TaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>19</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory></cac:TaxSubtotal></cac:TaxTotal>
<cac:LegalMonetaryTotal><cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount><cbc:TaxExclusiveAmount currencyID="EUR">90.00</cbc:TaxExclusiveAmount><cbc:TaxInclusiveAmount currencyID="EUR">107.10</cbc:TaxInclusiveAmount><cbc:AllowanceTotalAmount currencyID="EUR">10.00</cbc:AllowanceTotalAmount><cbc:PayableAmount currencyID="EUR">107.10</cbc:PayableAmount></cac:LegalMonetaryTotal>
<cac:CreditNoteLine><cbc:ID>1</cbc:ID><cbc:CreditedQuantity unitCode="H87">4</cbc:CreditedQuantity><cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount><cac:Item><cbc:Description>Returned in the original packaging</cbc:Description><cbc:Name>Network cable</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>S</cbc:ID><cbc:Percent>19</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item><cac:Price><cbc:PriceAmount currencyID="EUR">25.00</cbc:PriceAmount></cac:Price></cac:CreditNoteLine>
</CreditNote>`

/** A CII line item; every 50th has a description. */
function line(number: number) {
    return (
        `<a:IncludedSupplyChainTradeLineItem><a:AssociatedDocumentLineDocument><a:LineID>${number}</a:LineID></a:AssociatedDocumentLineDocument>` +
        `<a:SpecifiedTradeProduct><a:Name>Item ${number}</a:Name>${number % 50 === 0 ? `<a:Description>Batch ${number / 50}</a:Description>` : ''}</a:SpecifiedTradeProduct>` +
        `<a:SpecifiedLineTradeAgreement><a:NetPriceProductTradePrice><a:ChargeAmount>1.50</a:ChargeAmount></a:NetPriceProductTradePrice></a:SpecifiedLineTradeAgreement>` +
        `<a:SpecifiedLineTradeDelivery><a:BilledQuantity unitCode="C62">2</a:BilledQuantity></a:SpecifiedLineTradeDelivery>` +
        `<a:SpecifiedLineTradeSettlement><a:ApplicableTradeTax><a:TypeCode>VAT</a:TypeCode><a:CategoryCode>S</a:CategoryCode><a:RateApplicablePercent>19</a:RateApplicablePercent></a:ApplicableTradeTax>` +
        `<a:SpecifiedTradeSettlementLineMonetarySummation><a:LineTotalAmount>3.00</a:LineTotalAmount></a:SpecifiedTradeSettlementLineMonetarySummation></a:SpecifiedLineTradeSettlement></a:IncludedSupplyChainTradeLineItem>`
    )
}

/** A CII invoice with many line items. */
function manyLines(count: number) {
    return (
        `<i:CrossIndustryInvoice xmlns:i="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">` +
        `<i:ExchangedDocument><a:ID>RE-2026-0500</a:ID><a:TypeCode>380</a:TypeCode></i:ExchangedDocument><i:SupplyChainTradeTransaction>` +
        Array.from({ length: count }, (_, index) => line(index + 1)).join('') +
        `<a:ApplicableHeaderTradeSettlement><a:InvoiceCurrencyCode>EUR</a:InvoiceCurrencyCode></a:ApplicableHeaderTradeSettlement></i:SupplyChainTradeTransaction></i:CrossIndustryInvoice>`
    )
}

/** A supporting document of a CII invoice: a file, an address or both. */
function supportingDocument(id: string, content: string) {
    return `<a:AdditionalReferencedDocument><a:IssuerAssignedID>${id}</a:IssuerAssignedID>${content}</a:AdditionalReferencedDocument>`
}
function embedded(type: string, name: string, content: string) {
    return `<a:TypeCode>916</a:TypeCode><a:AttachmentBinaryObject mimeCode="${type}" filename="${name}">${content}</a:AttachmentBinaryObject>`
}

/** An invoice with a file, a disguised one, a damaged one and an address. */
const supportedInvoice =
    `<i:CrossIndustryInvoice xmlns:i="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">` +
    `<i:ExchangedDocument><a:ID>RE-2026-0600</a:ID><a:TypeCode>380</a:TypeCode></i:ExchangedDocument><i:SupplyChainTradeTransaction><a:ApplicableHeaderTradeAgreement>` +
    supportingDocument(
        'DOC-1',
        embedded('application/pdf', 'Time sheet.pdf', embeddedText),
    ) +
    supportingDocument(
        'DOC-2',
        embedded(
            'text/html',
            '..\\invoice&#x202E;fdp.html',
            Buffer.from('<script>opener.hacked = 1</script>').toString(
                'base64',
            ),
        ),
    ) +
    supportingDocument(
        'DOC-3',
        embedded('text/csv', 'hours.csv', 'not Base64!'),
    ) +
    supportingDocument(
        'DOC-4',
        `<a:URIID>https://documents.example/delivery-note.pdf</a:URIID><a:TypeCode>916</a:TypeCode>`,
    ) +
    `</a:ApplicableHeaderTradeAgreement></i:SupplyChainTradeTransaction></i:CrossIndustryInvoice>`

/** A PDF with one empty page and, if given, the XML of an invoice. */
function pdfWith(xml?: string, name = 'factur-x.xml'): Buffer {
    return pdfFromObjects([
        `<< /Type /Catalog /Pages 2 0 R ${xml === undefined ? '' : `/Names << /EmbeddedFiles << /Names [(${name}) 4 0 R] >> >> /AF [4 0 R]`} >>`,
        '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>',
        `<< /Type /Filespec /F (${name}) /UF (${name}) /AFRelationship /Alternative /EF << /F 5 0 R >> >>`,
        stream(xml ?? ''),
    ])
}

/** An invoice whose two pages show its values, but another due date. */
const comparedXml = `<?xml version="1.0" encoding="UTF-8"?>
<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">
<rsm:ExchangedDocument><ram:ID>RE-2026-0101</ram:ID><ram:TypeCode>380</ram:TypeCode><ram:IssueDateTime><udt:DateTimeString format="102">20261217</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument>
<rsm:SupplyChainTradeTransaction>
<ram:ApplicableHeaderTradeAgreement><ram:SellerTradeParty><ram:Name>Example Seller GmbH</ram:Name><ram:SpecifiedTaxRegistration><ram:ID schemeID="VA">DE123456789</ram:ID></ram:SpecifiedTaxRegistration></ram:SellerTradeParty><ram:BuyerTradeParty><ram:Name>Example Buyer AG</ram:Name></ram:BuyerTradeParty></ram:ApplicableHeaderTradeAgreement>
<ram:ApplicableHeaderTradeDelivery/>
<ram:ApplicableHeaderTradeSettlement><ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>
<ram:SpecifiedTradeSettlementPaymentMeans><ram:TypeCode>58</ram:TypeCode><ram:PayeePartyCreditorFinancialAccount><ram:IBANID>DE02120300000000202051</ram:IBANID></ram:PayeePartyCreditorFinancialAccount></ram:SpecifiedTradeSettlementPaymentMeans>
<ram:ApplicableTradeTax><ram:CalculatedAmount>19.00</ram:CalculatedAmount><ram:TypeCode>VAT</ram:TypeCode><ram:BasisAmount>100.00</ram:BasisAmount><ram:CategoryCode>S</ram:CategoryCode><ram:RateApplicablePercent>19</ram:RateApplicablePercent></ram:ApplicableTradeTax>
<ram:SpecifiedTradePaymentTerms><ram:DueDateDateTime><udt:DateTimeString format="102">20261231</udt:DateTimeString></ram:DueDateDateTime></ram:SpecifiedTradePaymentTerms>
<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:LineTotalAmount>100.00</ram:LineTotalAmount><ram:TaxBasisTotalAmount>100.00</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID="EUR">19.00</ram:TaxTotalAmount><ram:GrandTotalAmount>119.00</ram:GrandTotalAmount><ram:DuePayableAmount>119.00</ram:DuePayableAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>
</ram:ApplicableHeaderTradeSettlement>
</rsm:SupplyChainTradeTransaction>
</rsm:CrossIndustryInvoice>`

/** Lines of Helvetica text, each at its x and y. */
function textLines(texts: readonly (readonly [number, number, string])[]) {
    return stream(
        texts
            .map(([x, y, text]) => `BT /F 12 Tf ${x} ${y} Td (${text}) Tj ET`)
            .join('\n'),
    )
}

function textPage(contents: number) {
    return `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 800] /Resources << /Font << /F 5 0 R >> >> /Contents ${contents} 0 R >>`
}

/** The invoice on two pages: the header first, the totals second. */
function comparedPdf(): Buffer {
    return pdfFromObjects([
        '<< /Type /Catalog /Pages 2 0 R /Names << /EmbeddedFiles << /Names [(factur-x.xml) 8 0 R] >> >> /AF [8 0 R] >>',
        '<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>',
        textPage(6),
        textPage(7),
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>',
        textLines([
            [40, 760, 'Example Seller GmbH'],
            [40, 740, 'Example Buyer AG'],
            [40, 700, 'Invoice RE-2026-0101'],
            [40, 680, 'Invoice date: 17.12.2026'],
            [40, 660, 'Due date: 30.12.2026'],
        ]),
        textLines([
            [40, 760, 'Total excluding VAT'],
            [260, 760, '100,00 EUR'],
            [40, 740, 'VAT 19 %'],
            [260, 740, '19,00 EUR'],
            [40, 720, 'Amount due'],
            [260, 720, '119,00 EUR'],
            [40, 680, 'IBAN: DE02 1203 0000 0000 2020 51'],
            [40, 660, 'VAT ID: DE123456789'],
        ]),
        '<< /Type /Filespec /F (factur-x.xml) /UF (factur-x.xml) /AFRelationship /Alternative /EF << /F 9 0 R >> >>',
        stream(comparedXml),
    ])
}

/** The WebAssembly invoice reader as Vite emits it. */
const invoiceReader = /\/rentnerpdf_invoice-[\w-]+\.wasm$/
/**
 * The script of the PDF engine. The sidebar changes the size of the page, and
 * the viewer ends its worker and starts another one if it still paints then.
 */
const viewerWorker = /\/rentnerpdf_viewer-[\w-]+\.js$/
/** The code of the invoice tab, which the viewer loads when it opens. */
const tabCode = /\/(?:ViewerInvoice|read-xml-invoice)-[\w-]+\.js$/
/** The code of the comparison with the pages, which the tab loads on first use. */
const comparisonCode = /\/invoice-comparison-[\w-]+\.js$/
/**
 * The code of the validation section, which the tab loads with its first
 * result, and the hash of its report, which the PDF of an XML source shares.
 */
const validationCode =
    /\/(?:InvoiceValidation|sha256|xml-invoice-report)-[\w-]+\.js$/

/** The code that saves embedded files, which the tab loads with the first. */
const attachmentCode = /\/InvoiceAttachment-[\w-]+\.js$/

function panel(page: Page, name = 'Invoice data') {
    return page.getByRole('region', { name })
}

/** Opens `pdf` and its invoice tab; `onTab` runs just before the tab opens. */
async function open(page: Page, pdf: Buffer, onTab?: () => void) {
    await page.goto('/viewer.html?mode=sources&toolbar=invoice')
    await choose(page, pdf)
    await expect(canvas(page, 1)).toBeVisible()
    await button(page, 'Toggle sidebar').click()
    onTab?.()
    await button(page, 'Invoice').click()
}

/** The labels and values of a list of the invoice view. */
function fields(list: Locator) {
    return list.locator(':scope > div')
}

/** The section of the invoice view under a heading. */
function section(data: Locator, title: string) {
    return data.locator('section').filter({
        has: data
            .page()
            .getByRole('heading', { level: 3, name: title, exact: true }),
    })
}

/** How much of its content an element shows only after scrolling sideways. */
function hiddenWidth(locator: Locator) {
    return locator.evaluate((box) => box.scrollWidth - box.clientWidth)
}

/** The verdict of the validation. */
function verdict(page: Page) {
    return section(panel(page), 'Validation').getByRole('status')
}

/** Saves the report of the validation: its name and its JSON. */
async function downloadReport(page: Page) {
    const [file] = await Promise.all([
        page.waitForEvent('download'),
        button(page, 'Download report').click(),
    ])
    const text = (await buffer(await file.createReadStream())).toString()
    return {
        name: file.suggestedFilename(),
        text,
        report: JSON.parse(text) as Record<string, unknown>,
    }
}

function sha256(text: string) {
    return createHash('sha256').update(text, 'utf8').digest('hex')
}

/** The profile, syntax and rules of the validation. */
function validationDetails(page: Page) {
    return section(panel(page), 'Validation').locator(
        '[data-pdf-part~="invoiceValidationDetails"] > li',
    )
}

test('shows the invoice beside the page and saves the original XML', async ({
    page,
}) => {
    const requests: string[] = []
    // Record from the click on the tab: the tab's first requests can reach
    // the test together with the end of that click.
    await open(page, pdfWith(invoice), () =>
        page.on('request', (request) => {
            const method = request.method()
            requests.push(
                method === 'GET' ? request.url() : `${method} ${request.url()}`,
            )
        }),
    )
    const data = panel(page)
    await expect(data.getByRole('heading', { level: 3 })).toHaveText([
        'Comparison with the pages',
        'Validation',
        'Document',
        'Parties',
        'Totals',
    ])
    // BASIC WL does not carry what the rules of EN 16931 ask for.
    await expect(verdict(page)).toHaveText(
        'Not validatable. The profile BASIC WL does not conform to EN 16931, so its rules do not apply.',
    )
    await expect(verdict(page)).toHaveAttribute(
        'data-verdict',
        'not-validatable',
    )
    await expect(validationDetails(page)).toHaveText([
        'Profile: BASIC WL',
        'Syntax: Cross Industry Invoice (CII)',
    ])
    await expect(fields(data.locator('dl').first())).toHaveText([
        'Invoice numberCN-2026-0007',
        'Document typeCredit note (381)',
        'Issue dateDec 17, 2026',
        'CurrencyEuro (EUR)',
        'ProfileBASIC WL',
        'SyntaxCross Industry Invoice (CII)',
    ])
    await expect(fields(data.locator('dl').nth(1))).toHaveText([
        'NameMüller & Partner',
        'Address12345 MusterstadtGermany (DE)',
    ])
    await expect(fields(data.locator('dl').nth(2))).toHaveText([
        'NameBeispiel <AG>',
    ])
    await expect(
        page.getByRole('table', { name: 'Totals' }).getByRole('row'),
    ).toHaveText([
        'Total without VAT€100.00',
        'VAT€19.00',
        'Total with VAT€119.00',
        'Amount due€119.00',
    ])
    // The sidebar makes room for the invoice beside the page.
    expect(
        await page
            .getByRole('complementary', { name: 'PDF sidebar' })
            .evaluate((sidebar) => sidebar.getBoundingClientRect().width),
    ).toBeGreaterThan(212)
    await expect(canvas(page, 1)).toBeVisible()
    expect((await download(page, 'Download XML')).toString()).toBe(invoice)
    // The tab loads its code, the invoice reader, the comparison and the
    // validation on first use; the XML never leaves the page.
    // A request to another origin or with a query could carry it away.
    const { origin } = new URL(page.url())
    const expected = [
        viewerWorker,
        tabCode,
        invoiceReader,
        comparisonCode,
        validationCode,
    ]
    expect(
        requests.filter(
            (url) =>
                !url.startsWith('blob:') &&
                !(
                    url.startsWith(`${origin}/`) &&
                    expected.some((code) => code.test(url))
                ),
        ),
    ).toEqual([])
    expect(
        requests.filter((url) => invoiceReader.test(new URL(url).pathname)),
    ).toHaveLength(1)
})

test('shows a UBL credit note in tables and with the original values', async ({
    page,
}) => {
    await open(page, pdfWith(creditNote, 'xrechnung.xml'))
    const data = panel(page)
    await expect(data.getByRole('heading', { level: 3 })).toHaveText([
        'Comparison with the pages',
        'Validation',
        'Document',
        'Parties',
        'References',
        'Line items (1)',
        'Allowances and charges',
        'VAT breakdown',
        'Totals',
        'Payment',
        'Notes',
    ])
    const lines = page.getByRole('table', { name: 'Line items (1)' })
    await expect(lines.getByRole('columnheader')).toHaveText([
        'No.',
        'Item',
        'Quantity',
        'Unit price',
        'VAT',
        'Net amount',
    ])
    await expect(lines.getByRole('row').nth(1)).toHaveText(
        '1▸ Network cable4 pieces (H87)€25.00S 19%€100.00',
    )
    await expect(
        page.getByRole('table', { name: 'VAT breakdown' }).getByRole('row'),
    ).toHaveText([
        'CategoryRateTaxable amountVAT amount',
        'Standard rate (S)19%€90.00€17.10',
    ])
    await expect(
        page
            .getByRole('table', { name: 'Allowances and charges' })
            .getByRole('row')
            .nth(1),
    ).toHaveText('AllowanceLoyalty discountS 19%€10.00')
    await expect(fields(data.locator('dl').nth(2))).toHaveText([
        'NameExample Buyer GmbH',
        'Address1010 ViennaAustria (AT)',
    ])
    await expect(fields(data.locator('dl').last())).toHaveText([
        'NoteCredit for the returned goods.',
    ])
    // The comparison with the pages lists the IBAN as well.
    const payment = section(data, 'Payment')
    await expect(payment.getByText('DE02 1203 0000 0000 2020 51')).toBeVisible()

    // The keyboard switches to the values of the XML and back.
    const original = button(page, 'Show original values')
    await original.focus()
    await page.keyboard.press('Space')
    await expect(original).toHaveAttribute('aria-pressed', 'true')
    await expect(fields(data.locator('dl').first()).nth(2)).toHaveText(
        'Issue date2026-12-18',
    )
    await expect(payment.getByText('DE02120300000000202051')).toBeVisible()
    await page.keyboard.press('Enter')
    await expect(original).toHaveAttribute('aria-pressed', 'false')
    await expect(fields(data.locator('dl').first()).nth(2)).toHaveText(
        'Issue dateDec 18, 2026',
    )
})

test('saves the files that the invoice embeds and opens none', async ({
    page,
}) => {
    const requests: string[] = []
    await open(page, pdfWith(supportedInvoice), () =>
        page.on('request', (request) => requests.push(request.url())),
    )
    const documents = fields(section(panel(page), 'References').locator('dl'))
    await expect(documents).toHaveText([
        'Supporting documentDOC-1Time sheet.pdf, application/pdfDownload Time sheet.pdf',
        /^Supporting documentDOC-2.*Download _invoicefdp\.html$/,
        'Supporting documentDOC-3hours.csv, text/csvDownload hours.csv',
        'Supporting documentDOC-4https://documents.example/delivery-note.pdf',
    ])
    // An address is a text, not a link.
    await expect(panel(page).getByRole('link')).toHaveCount(0)

    // The keyboard goes from file to file and saves them.
    const first = button(page, 'Download Time sheet.pdf')
    await first.focus()
    expect(await saveFile(page, () => page.keyboard.press('Enter'))).toEqual({
        name: 'Time sheet.pdf',
        bytes: embeddedBytes,
    })
    await page.keyboard.press('Tab')
    const disguised = button(page, 'Download _invoicefdp.html')
    await expect(disguised).toBeFocused()
    expect(await saveFile(page, () => page.keyboard.press('Space'))).toEqual({
        name: '_invoicefdp.html',
        bytes: Buffer.from('<script>opener.hacked = 1</script>'),
    })

    const error = page.getByTestId('viewer-error')
    await expect(error).toBeEmpty()
    await button(page, 'Download hours.csv').click()
    await expect(documents.nth(2).getByRole('alert')).toHaveText(
        'Could not save this file: its content is damaged.',
    )
    await expect(panel(page).getByRole('alert')).toHaveCount(1)
    await expect(error).toHaveText(
        'Error: A file embedded in the invoice is not valid Base64',
    )

    // Nothing opened, and nothing asked for the external address.
    expect(page.context().pages()).toHaveLength(1)
    expect(requests.filter((url) => url.includes('documents.example'))).toEqual(
        [],
    )
    expect(
        requests.filter((url) => attachmentCode.test(new URL(url).pathname)),
    ).toHaveLength(1)
})

test('validates the invoice and goes from a finding to its section', async ({
    page,
}) => {
    await open(page, pdfWith(creditNote, 'xrechnung.xml'))
    const data = panel(page)
    const validation = section(data, 'Validation')
    await expect(verdict(page)).toHaveText('Invalid: 8 errors.')
    await expect(verdict(page)).toHaveAttribute('data-verdict', 'invalid')
    await expect(validation).toContainText(
        'It is not a legal or tax assessment of the invoice.',
    )
    await expect(validationDetails(page)).toHaveText([
        'Profile: XRECHNUNG',
        'Syntax: UBL credit note',
        'Rules: EN 16931 and XRechnung 3.0.2',
    ])
    await expect(
        validation.getByRole('heading', { level: 4, name: 'Not checked' }),
    ).toBeVisible()

    // The errors come first and open, each with its rule, terms and place.
    const errors = validation.getByRole('list', { name: 'Errors (8)' })
    const findings = errors.getByRole('listitem')
    await expect(findings).toHaveCount(8)
    await expect(
        findings.locator('[data-pdf-part~="invoiceFindingRule"]'),
    ).toHaveText([
        'BR-CO-26',
        'BR-S-02',
        'BR-S-03',
        'BR-DE-16',
        'BR-DE-2',
        'PEPPOL-EN16931-R001',
        'PEPPOL-EN16931-R010',
        'PEPPOL-EN16931-R020',
    ])
    await expect(findings.first()).toContainText(
        'BR-CO-26 · BT-29, BT-30, BT-31',
    )
    await expect(
        findings.first().locator('[data-pdf-part~="invoiceFindingPosition"]'),
    ).toHaveText(
        'Line 10, column 1 /CreditNote[1]/cac:AccountingSupplierParty[1]',
    )

    // The keyboard closes and opens the list.
    await validation.locator('summary').focus()
    await page.keyboard.press('Enter')
    await expect(errors).toBeHidden()
    await page.keyboard.press('Space')
    await expect(findings).toHaveCount(8)
    await expect(errors).toBeVisible()

    // A finding moves the focus to the section that shows its terms.
    const document = data.getByRole('heading', {
        level: 3,
        name: 'Document',
        exact: true,
    })
    await button(page, 'PEPPOL-EN16931-R001 in Document').focus()
    await page.keyboard.press('Enter')
    await expect(document).toBeFocused()
    await expect(document).toBeInViewport()
    await button(page, 'BR-DE-2 in Parties').click()
    await expect(
        data.getByRole('heading', { level: 3, name: 'Parties', exact: true }),
    ).toBeFocused()

    // The report saves the result, named after the PDF.
    const { name, text, report } = await downloadReport(page)
    expect(name).toBe('source-validation.json')
    expect(text.endsWith('}\n')).toBe(true)
    expect(Object.keys(report)).toEqual([
        'format',
        'formatVersion',
        'generator',
        'file',
        'status',
        'message',
        'syntax',
        'profile',
        'specificationId',
        'rules',
        'errors',
        'warnings',
        'truncated',
        'unchecked',
        'findings',
        'note',
    ])
    expect(report).toMatchObject({
        format: 'rentnerpdf-invoice-validation',
        formatVersion: 1,
        generator: { name: 'RentnerPDF' },
        file: {
            name: 'xrechnung.xml',
            size: Buffer.byteLength(creditNote),
            sha256: sha256(creditNote),
        },
        status: 'invalid',
        syntax: 'ubl-credit-note',
        profile: 'XRECHNUNG',
        rules: { checked: ['EN 16931', 'XRechnung 3.0.2'] },
        errors: 8,
        warnings: 0,
        note: expect.stringContaining('not a legal or tax assessment'),
    })
    expect(
        (report.findings as { rule: string }[]).map(({ rule }) => rule),
    ).toEqual([
        'BR-CO-26',
        'BR-S-02',
        'BR-S-03',
        'BR-DE-16',
        'BR-DE-2',
        'PEPPOL-EN16931-R001',
        'PEPPOL-EN16931-R010',
        'PEPPOL-EN16931-R020',
    ])
    // The same result gives the same report.
    expect((await downloadReport(page)).text).toBe(text)
})

test('compares the invoice with the pages, marks its values and goes to them', async ({
    page,
}) => {
    await open(page, comparedPdf())
    const data = panel(page)
    await expect(
        data.getByRole('status').filter({ hasText: 'matching' }),
    ).toHaveText('1 different, 14 matching')
    await expect(data).toContainText(
        'it does not replace a validation of the invoice',
    )
    const compared = page
        .getByRole('list', { name: 'Comparison with the pages' })
        .getByRole('listitem')
    await expect(compared).toHaveCount(15)
    await expect(compared.first()).toHaveText(
        'Due dateDec 31, 2026DiffersThe page shows “30.12.2026”.Page 1',
    )
    await expect(compared.first()).toHaveAttribute('data-status', 'different')

    // The values of the first page are marked on their text.
    function marks(number: number) {
        return page.locator(
            `[data-page-number="${number}"] [data-pdf-part="mark"]`,
        )
    }
    await expect(marks(1)).toHaveCount(5)
    const numberLine = page
        .locator('[data-page-number="1"] [data-text-layer] > span')
        .filter({ hasText: 'Invoice RE-2026-0101' })
    const [mark, text] = await Promise.all(
        [marks(1).first(), numberLine].map((locator) => locator.boundingBox()),
    )
    // The number is the end of its line: 12 of its 20 letters.
    expect(Math.abs(mark!.y - text!.y)).toBeLessThan(4)
    expect(
        Math.abs(mark!.x + mark!.width - (text!.x + text!.width)),
    ).toBeLessThan(4)
    expect(mark!.width / text!.width).toBeCloseTo(0.6, 1)

    // The button goes to the amount, below the top of the second page.
    const viewport = page.getByRole('region', { name: 'PDF pages' })
    function scrollTop() {
        return viewport.evaluate((element) => element.scrollTop)
    }
    const firstPage = await canvas(page, 1).boundingBox()
    await button(page, 'Amount due on page 2').click()
    await expect.poll(scrollTop).toBeGreaterThan(firstPage!.height)
    await expect(
        page
            .locator('[data-page-number="2"] [data-text-layer] > span')
            .filter({ hasText: '119,00 EUR' }),
    ).toBeInViewport()
    await expect(marks(2)).toHaveCount(6)

    // The marks belong to the tab, not to the comments of the PDF.
    await button(page, 'Thumbnails').click()
    await expect(marks(2)).toHaveCount(0)
    await expect(marks(1)).toHaveCount(0)
})

test('shows, compares and validates the invoice in German', async ({
    page,
}) => {
    await page.goto('/viewer.html?mode=sources&toolbar=invoice&language=de')
    await choose(page, comparedPdf())
    await button(page, 'Seitenleiste ein- oder ausblenden').click()
    await button(page, 'Rechnung').click()
    const data = panel(page, 'Rechnungsdaten')
    // The comparison finds the same as in English.
    const comparison = section(data, 'Vergleich mit den Seiten')
    await expect(comparison.getByRole('status')).toHaveText(
        '1 abweichend, 14 übereinstimmend',
    )
    await expect(comparison.getByRole('listitem').first()).toHaveText(
        'Fällig am31.12.2026Weicht abDie Seite zeigt „30.12.2026“.Seite 1',
    )
    await button(page, 'Zahlbetrag auf Seite 2').click()
    await expect(page.getByLabel('Seitenzahl')).toHaveValue('2')

    await expect(
        page.getByRole('table', { name: 'Gesamtsummen' }).getByRole('row'),
    ).toHaveText([
        'Positionssumme100,00\u00a0€',
        'Summe ohne USt.100,00\u00a0€',
        'USt. gesamt19,00\u00a0€',
        'Summe inkl. USt.119,00\u00a0€',
        'Zahlbetrag119,00\u00a0€',
    ])
    await expect(
        page
            .getByRole('table', { name: 'Umsatzsteueraufschlüsselung' })
            .getByRole('row')
            .nth(1),
    ).toHaveText('Normalsatz (S)19\u00a0%100,00\u00a0€19,00\u00a0€')
    const document = fields(section(data, 'Dokument').locator('dl'))
    await expect(document.nth(2)).toHaveText('Rechnungsdatum17.12.2026')
    await button(page, 'Originalwerte anzeigen').click()
    await expect(document.nth(2)).toHaveText('Rechnungsdatum20261217')
    await button(page, 'Originalwerte anzeigen').click()

    // The findings keep the English sentence of the rule, marked as such.
    const validation = section(data, 'Prüfung')
    await expect(validation.getByRole('status')).toHaveText(
        /^Ungültig: \d+ Fehler\.$/,
    )
    const [finding] = await validation
        .getByRole('listitem')
        .filter({
            has: page.locator('[data-pdf-part~="invoiceFindingRule"]'),
        })
        .all()
    await expect(finding!.locator('p[lang="en"]')).toHaveText(/\w+/)
    await expect(finding!).toContainText(/Zeile \d+, Spalte \d+/)
    // Nothing in the tab is wider than the tab.
    expect(
        await data.evaluate((pane) => pane.scrollWidth <= pane.clientWidth),
    ).toBe(true)
    await expect(page.getByTestId('viewer-error')).toBeEmpty()
})

for (const { language, sidebar, tab, name, comparison, lines } of [
    {
        language: 'en',
        sidebar: 'Toggle sidebar',
        tab: 'Invoice',
        name: 'Invoice data',
        comparison: 'Comparison with the pages',
        lines: 'Line items (1)',
    },
    {
        language: 'de',
        sidebar: 'Seitenleiste ein- oder ausblenden',
        tab: 'Rechnung',
        name: 'Rechnungsdaten',
        comparison: 'Vergleich mit den Seiten',
        lines: 'Positionen (1)',
    },
])
    test(`fits the invoice into a narrow viewer (${language})`, async ({
        page,
    }) => {
        // The viewer is 440 pixels wide, and then as wide as on a phone.
        await page.setViewportSize({ width: 456, height: 812 })
        await page.goto(
            `/viewer.html?mode=sources&toolbar=invoice&language=${language}`,
        )
        await choose(page, pdfWith(creditNote, 'xrechnung.xml'))
        await button(page, sidebar).click()
        await button(page, tab).click()
        const data = panel(page, name)
        await expect(
            section(data, comparison).getByRole('listitem').first(),
        ).toBeVisible()
        await expect(
            data.locator('[data-pdf-part~="invoiceFinding"]').first(),
        ).toBeVisible()

        // The tab takes the width of the viewer, and its text wraps there.
        const viewer = page.locator('[data-pdf-part="root"]')
        async function checkWidth() {
            const [outer, inner] = await Promise.all(
                [viewer, data].map((locator) => locator.boundingBox()),
            )
            expect(await hiddenWidth(data)).toBe(0)
            expect(inner!.width).toBeGreaterThan(outer!.width - 4)
        }
        await checkWidth()
        await page.setViewportSize({ width: 375, height: 812 })
        await checkWidth()

        // The columns keep their words whole. Without room for them, the
        // table scrolls on its own, also with the keyboard.
        const linesOfHeaders = await page
            .locator('[data-pdf-part~="invoiceTable"] th[scope="col"]')
            .evaluateAll((cells) =>
                cells.map((cell) => {
                    const text = document.createRange()
                    text.selectNodeContents(cell)
                    return text.getClientRects().length
                }),
            )
        expect(new Set(linesOfHeaders)).toEqual(new Set([1]))
        const frame = page.getByRole('region', { name: lines, exact: true })
        expect(await hiddenWidth(frame)).toBeGreaterThan(0)
        await data
            .getByRole('heading', { level: 3, name: lines, exact: true })
            .focus()
        await page.keyboard.press('Tab')
        await expect(frame).toBeFocused()
        await page.keyboard.press('ArrowRight')
        await expect
            .poll(() => frame.evaluate((box) => box.scrollLeft))
            .toBeGreaterThan(0)
        expect(await data.evaluate((pane) => pane.scrollLeft)).toBe(0)
    })

test('makes way for the pages that the invoice covers in a narrow viewer', async ({
    page,
}) => {
    await page.setViewportSize({ width: 375, height: 812 })
    await open(page, comparedPdf())
    const data = panel(page)
    const pages = page.getByRole('region', { name: 'PDF pages' })
    const toggle = button(page, 'Toggle sidebar')
    const amount = button(page, 'Amount due on page 2')
    await expect(amount).toBeVisible()
    await expect(canvas(page, 1)).toBeHidden()

    // The button of a value shows it on its page, still marked.
    await amount.focus()
    function scrollTop() {
        return data.evaluate((pane) => pane.scrollTop)
    }
    const place = await scrollTop()
    await page.keyboard.press('Enter')
    await expect(
        page
            .locator('[data-page-number="2"] [data-text-layer] > span')
            .filter({ hasText: '119,00 EUR' }),
    ).toBeInViewport()
    await expect(
        page.locator('[data-page-number="2"] [data-pdf-part="mark"]'),
    ).toHaveCount(6)
    await expect(data).toBeHidden()
    await expect(pages).toBeFocused()
    await expect(toggle).toHaveAttribute('aria-expanded', 'false')

    // The invoice comes back where it was, and takes the focus along.
    await page.keyboard.press('b')
    await expect(data).toBeFocused()
    await expect(amount).toBeInViewport()
    expect(await scrollTop()).toBe(place)
    await expect(pages).toBeHidden()
    await expect(toggle).toHaveAttribute('aria-expanded', 'true')

    // The toolbar goes to a page as well, and so does a search.
    await button(page, 'Previous page').click()
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(data).toBeHidden()
    await toggle.click()
    await expect(data).toBeVisible()
    await button(page, 'Search PDF').click()
    const search = page.getByRole('searchbox', { name: 'Find in document' })
    await search.fill('Example Buyer')
    await expect(canvas(page, 1)).toBeInViewport()
    await expect(search).toBeFocused()

    // Beside the other tabs, the pages stay in view.
    await toggle.click()
    await expect(data).toBeVisible()
    await button(page, 'Thumbnails').click()
    await expect(canvas(page, 1)).toBeInViewport()
})

test('shows many line items and opens their details with the keyboard', async ({
    page,
}) => {
    await open(page, pdfWith(manyLines(500)))
    const lines = page.getByRole('table', { name: 'Line items (500)' })
    await expect(lines.getByRole('row')).toHaveCount(501)
    await expect(lines.getByRole('row').last()).toHaveText(
        '500▸ Item 5002 units (C62)€1.50S 19%€3.00',
    )
    // Only the lines with more than their columns have details.
    await expect(lines.getByRole('button')).toHaveCount(10)
    // From the heading, where a finding of the validation moves the focus,
    // the keyboard goes on to the first line with details.
    await panel(page)
        .getByRole('heading', { level: 3, name: 'Line items (500)' })
        .focus()
    await page.keyboard.press('Tab')
    const details = button(page, 'Item 50')
    await expect(details).toBeFocused()
    await expect(details).toHaveAttribute('aria-expanded', 'false')
    await page.keyboard.press('Enter')
    await expect(details).toHaveAttribute('aria-expanded', 'true')
    const row = page.locator(
        `[id="${await details.getAttribute('aria-controls')}"]`,
    )
    await expect(row).toHaveText('DescriptionBatch 1')
    await expect(lines.getByRole('row')).toHaveCount(502)
    await page.keyboard.press('Space')
    await expect(row).toHaveCount(0)
})

test('reads the invoice data in the worker where the page may not compile WebAssembly', async ({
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

    // The worker validates as well, and the page saves its report.
    await choose(page, pdfWith(creditNote, 'xrechnung.xml'))
    await expect(verdict(page)).toHaveText('Invalid: 8 errors.')
    const { report } = await downloadReport(page)
    expect(report).toMatchObject({
        file: { name: 'xrechnung.xml', sha256: sha256(creditNote) },
        status: 'invalid',
        errors: 8,
    })

    // The page itself decodes and saves the embedded files.
    await choose(page, pdfWith(supportedInvoice))
    expect(
        await saveFile(page, () =>
            button(page, 'Download Time sheet.pdf').click(),
        ),
    ).toEqual({ name: 'Time sheet.pdf', bytes: embeddedBytes })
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
