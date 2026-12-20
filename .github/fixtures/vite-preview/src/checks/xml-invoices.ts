// readXmlInvoice() next to the DOMParser of the browser: every value of the
// invoice data has the text that the DOM has at the value's path, and the
// reader refuses the malformed XML that the DOMParser refuses. And
// renderXmlInvoice() with the reader's module and a worker engine.
import {
    createInvoice,
    type InvoiceInput,
    invoiceToXml,
    type InvoiceXmlFormat,
    readXmlInvoice,
    renderXmlInvoice,
    RentnerPdfError,
    type XmlInvoiceValue,
} from '@rentnerkev/pdf'
import { ASSET_BASE_URL, createPdfEngine } from '../pdf/engine.ts'

const standardVat = { category: 'S', rate: '19' } as const

/** An invoice with the characters that XML has to escape. */
const invoiceInput: InvoiceInput = {
    number: 'RE-2026-0100',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    deliveryDate: '2026-11-30',
    currency: 'EUR',
    buyerReference: '04011000-12345-34',
    seller: {
        id: 'SELLER-1',
        name: 'Müller & Söhne <Example>',
        address: {
            line1: 'Example Street 1',
            line2: 'Building "B"',
            city: 'Berlin',
            postalCode: '10115',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
        legalRegistrationId: 'HRB 12345',
        electronicAddress: { id: 'seller@example.com', scheme: 'EM' },
        contact: {
            name: 'Accounts',
            telephone: '+49 30 1234567',
            email: 'accounts@example.com',
        },
    },
    buyer: {
        name: "Example Buyer's Office",
        address: {
            line1: 'Example Street 2',
            city: 'Hamburg',
            postalCode: '20095',
            countryCode: 'DE',
        },
        vatId: 'DE987654321',
        electronicAddress: { id: 'buyer@example.com', scheme: 'EM' },
    },
    lines: [
        {
            name: 'Consulting \u{1F600} & support',
            unitCode: 'HUR',
            quantity: '1.25',
            unitPrice: '82.50',
            tax: standardVat,
        },
        {
            name: 'Printed guide',
            unitCode: 'C62',
            quantity: '2',
            unitPrice: '9.95',
            tax: { category: 'S', rate: '7' },
        },
    ],
    allowances: [{ amount: '5.00', tax: standardVat, reason: 'Loyalty <5%>' }],
    payment: {
        iban: 'DE02120300000000202051',
        bic: 'BYLADEM1001',
        accountName: 'Müller & Söhne',
        reference: 'RE-2026-0100',
    },
    paymentTerms: 'Pay within 14 days.',
    notes: ['First note', 'Second note with "quotes"'],
}

const formats: readonly InvoiceXmlFormat[] = [
    'factur-x',
    'xrechnung-cii',
    'xrechnung-ubl',
]

/**
 * CII with other prefixes than usual, character references, comments,
 * a processing instruction, CDATA, CRLF line ends and a redeclared default
 * namespace.
 */
const handWrittenCii = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!-- Synthetic invoice -->',
    '<i:CrossIndustryInvoice xmlns:i="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:a="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:u="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">',
    '<i:ExchangedDocumentContext><a:GuidelineSpecifiedDocumentContextParameter><a:ID>urn:factur-x.eu:1p0:basicwl</a:ID></a:GuidelineSpecifiedDocumentContextParameter></i:ExchangedDocumentContext>',
    '<i:ExchangedDocument><a:ID> CN-2026-0007 </a:ID><a:TypeCode>381</a:TypeCode><a:IssueDateTime><u:DateTimeString format="102">20261217</u:DateTimeString></a:IssueDateTime>',
    '<a:IncludedNote><a:Content>Line one\r\n\tline two &#x1F600;<?keep this?></a:Content><a:SubjectCode>AAI</a:SubjectCode></a:IncludedNote></i:ExchangedDocument>',
    '<i:SupplyChainTradeTransaction>',
    '<a:ApplicableHeaderTradeAgreement>',
    '<a:SellerTradeParty><a:Name>M&#xFC;ller &amp; Partner</a:Name><a:PostalTradeAddress><a:PostcodeCode>12345</a:PostcodeCode><a:CityName>Musterstadt</a:CityName><a:CountryID>DE</a:CountryID></a:PostalTradeAddress>',
    '<a:SpecifiedTaxRegistration><a:ID schemeID="VA">DE123456789</a:ID></a:SpecifiedTaxRegistration></a:SellerTradeParty>',
    "<a:BuyerTradeParty><a:Name><![CDATA[Beispiel <AG>]]> &amp; Co</a:Name><a:URIUniversalCommunication><a:URIID schemeID='EM'>buyer@example.com</a:URIID></a:URIUniversalCommunication></a:BuyerTradeParty>",
    '</a:ApplicableHeaderTradeAgreement>',
    '<a:ApplicableHeaderTradeDelivery/>',
    '<ApplicableHeaderTradeSettlement xmlns="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100"><InvoiceCurrencyCode>EUR</InvoiceCurrencyCode>',
    '<SpecifiedTradeSettlementHeaderMonetarySummation><TaxBasisTotalAmount>100.00</TaxBasisTotalAmount><TaxTotalAmount currencyID="&#69;UR">19.00</TaxTotalAmount><a:GrandTotalAmount>119.00</a:GrandTotalAmount><DuePayableAmount>119.00</DuePayableAmount></SpecifiedTradeSettlementHeaderMonetarySummation></ApplicableHeaderTradeSettlement>',
    '</i:SupplyChainTradeTransaction>',
    '</i:CrossIndustryInvoice>',
].join('\r\n')

/** A UBL credit note with other prefixes, single quotes and line ends. */
const handWrittenUbl = [
    "<?xml version='1.0'?>",
    '<CreditNote xmlns="urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2" xmlns:g="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:b="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">',
    '\t<b:CustomizationID>urn:cen.eu:en16931:2017</b:CustomizationID>',
    '\t<b:ID>CN-2026-0008</b:ID>',
    '\t<b:IssueDate>2026-12-17</b:IssueDate>',
    '\t<b:CreditNoteTypeCode>381</b:CreditNoteTypeCode>',
    '\t<b:Note>Gutschrift f&#252;r &quot;Wartung&quot;</b:Note>',
    '\t<b:Note>Second</b:Note>',
    "\t<b:DocumentCurrencyCode listID='ISO4217'>EUR</b:DocumentCurrencyCode>",
    '\t<g:AccountingSupplierParty><g:Party><g:PartyLegalEntity><b:RegistrationName>Seller &lt;GmbH&gt;</b:RegistrationName></g:PartyLegalEntity></g:Party></g:AccountingSupplierParty>',
    '\t<g:LegalMonetaryTotal><b:TaxExclusiveAmount currencyID="EUR">10.00</b:TaxExclusiveAmount><b:PayableAmount currencyID="EUR">11.90</b:PayableAmount></g:LegalMonetaryTotal>',
    '\t<g:CreditNoteLine><b:ID>1</b:ID><b:CreditedQuantity unitCode="C62">1</b:CreditedQuantity><b:LineExtensionAmount currencyID="EUR">10.00</b:LineExtensionAmount>',
    '\t\t<g:Item><b:Name>Item \u{1F600}</b:Name></g:Item><g:Price><b:PriceAmount currencyID="EUR">10.00</b:PriceAmount></g:Price></g:CreditNoteLine>',
    '\t<g:CreditNoteLine><b:ID>2</b:ID><b:Note/></g:CreditNoteLine>',
    '</CreditNote>',
].join('\r')

/** Markup that XML 1.0 with namespaces does not allow. */
const malformed: readonly string[] = [
    '',
    'no markup',
    '<a>',
    '<a></b>',
    '<a><b></a></b>',
    '<a/><b/>',
    '<a/>text',
    '<a x="1" x="2"/>',
    '<p:a/>',
    '<a p:x="1"/>',
    '<a>&unknown;</a>',
    '<a>& b</a>',
    '<a b="<"/>',
    '<a b=1/>',
    '<a b="1"c="2"/>',
    '<a>]]></a>',
    '<a><!-- x -- y --></a>',
    '<a><![CDATA[x</a>',
    '<a>\u0001</a>',
    '<a>&#0;</a>',
    ' <?xml version="1.0"?><a/>',
    handWrittenCii.replace('</i:ExchangedDocument>', ''),
]

/** Well-formed markup that is no invoice. */
const wellFormed: readonly string[] = [
    '<a>&#x1F600;&lt;&gt;&amp;&apos;&quot;</a>',
    '<a xmlns:p="urn:p" p:x="1"><p:b/></a>',
    '<?xml version="1.0" encoding="UTF-8"?>\r\n<!-- c -->\r\n<?pi data?>\r\n<a/>\r\n',
    '<a b=\'"\' c="\'"/>',
    '<a><![CDATA[<b>]]></a>',
]

function valuesOf(
    node: unknown,
    found: XmlInvoiceValue[] = [],
): readonly XmlInvoiceValue[] {
    if (Array.isArray(node)) for (const item of node) valuesOf(item, found)
    else if (typeof node === 'object' && node !== null) {
        if (typeof (node as { readonly text?: unknown }).text === 'string')
            found.push(node as XmlInvoiceValue)
        for (const child of Object.values(node)) valuesOf(child, found)
    }
    return found
}

/** The element of a path in the DOM, found by name and position. */
function elementAt(document: Document, steps: readonly string[]) {
    let element: Element | undefined
    for (const step of steps) {
        const [, name, position] = /^(.+)\[(\d+)\]$/.exec(step) ?? []
        const candidates: readonly Element[] =
            element === undefined
                ? [document.documentElement]
                : Array.from(element.children)
        // Positions count the siblings of the same namespace and local name.
        const counts = new Map<string, number>()
        element = candidates.find((candidate) => {
            const key = `${candidate.namespaceURI ?? ''} ${candidate.localName}`
            const count = (counts.get(key) ?? 0) + 1
            counts.set(key, count)
            return candidate.tagName === name && String(count) === position
        })
        if (element === undefined) return undefined
    }
    return element
}

/** The character data directly in an element, CDATA sections included. */
const ownText = (element: Element): string =>
    Array.from(element.childNodes, (node) =>
        node.nodeType === Node.TEXT_NODE ||
        node.nodeType === Node.CDATA_SECTION_NODE
            ? (node as CharacterData).data
            : '',
    ).join('')

/** The offsets at which the lines of the XML start. */
function lineStarts(xml: string): readonly number[] {
    const starts = [0]
    for (const { index } of xml.matchAll(/\r\n?|\n/g))
        starts.push(index + (xml.startsWith('\r\n', index) ? 2 : 1))
    return starts
}

/** What differs between a value of the reader and the DOM of the XML. */
function mismatchOf(
    xml: string,
    starts: readonly number[],
    document: Document,
    value: XmlInvoiceValue,
): string | undefined {
    const steps = value.path.split('/').slice(1)
    const attribute = steps.at(-1)?.startsWith('@')
        ? steps.pop()!.slice(1)
        : undefined
    const element = elementAt(document, steps)
    if (element === undefined) return 'no element at the path'
    const text =
        attribute === undefined
            ? ownText(element)
            : element.getAttribute(attribute)
    if (text !== value.text)
        return `text ${JSON.stringify(value.text)} instead of ${JSON.stringify(text)}`
    const offset = (starts[value.line - 1] ?? Number.NaN) + value.column - 1
    if (!new RegExp(`^<${element.tagName}[\\s/>]`).test(xml.slice(offset)))
        return `line ${value.line} and column ${value.column} are not at <${element.tagName}`
    return undefined
}

const domError = (xml: string): boolean =>
    new DOMParser()
        .parseFromString(xml, 'application/xml')
        .getElementsByTagName('parsererror').length > 0

export async function compareXmlInvoices() {
    const invoice = createInvoice(invoiceInput)
    const creditNote = createInvoice({
        ...invoiceInput,
        number: 'CN-2026-0101',
        type: 'credit-note',
    })
    const documents = [
        ...[invoice, creditNote].flatMap((source) =>
            formats.map((format) => ({
                name: `${source.number} ${format}`,
                xml: invoiceToXml(source, { format }),
            })),
        ),
        { name: 'hand-written CII', xml: handWrittenCii },
        { name: 'hand-written UBL', xml: handWrittenUbl },
    ]
    const mismatches: string[] = []
    let values = 0
    const read = []
    for (const { name, xml } of documents) {
        // Bytes as a PDF holds them, decoded by the reader, which loads its
        // WebAssembly module on the first call.
        // eslint-disable-next-line no-await-in-loop -- one reading at a time
        const reading = await readXmlInvoice(new TextEncoder().encode(xml), {
            assetBaseUrl: ASSET_BASE_URL,
        })
        if (reading.status !== 'ready') {
            read.push({ name, status: reading.status })
            continue
        }
        const document = new DOMParser().parseFromString(xml, 'application/xml')
        const starts = lineStarts(xml)
        for (const value of valuesOf(reading.invoice)) {
            values += 1
            const mismatch = mismatchOf(xml, starts, document, value)
            if (mismatch !== undefined)
                mismatches.push(`${name} ${value.path}: ${mismatch}`)
        }
        read.push({
            name,
            status: reading.status,
            syntax: reading.invoice.syntax,
            number: reading.invoice.number?.value,
        })
    }
    const refusals = await Promise.all(
        [...malformed, ...wellFormed].map(async (xml) => ({
            xml,
            reader: (
                await readXmlInvoice(xml, { assetBaseUrl: ASSET_BASE_URL })
            ).status,
            domError: domError(xml),
        })),
    )
    return { documents: read, values, mismatches, refusals }
}

/**
 * Renders the hand-written UBL credit note as a PDF view in German, and
 * refuses XML of another kind.
 */
export async function renderXmlInvoices() {
    const engine = await createPdfEngine()
    try {
        const options = {
            fileName: 'credit-note.xml',
            locale: 'de',
            assetBaseUrl: ASSET_BASE_URL,
            engine,
        } as const
        const pdf = await renderXmlInvoice(
            new TextEncoder().encode(handWrittenUbl),
            options,
        )
        const text = new TextDecoder('latin1').decode(pdf)
        const refusal = await renderXmlInvoice('<a/>', options).then(
            () => 'rendered',
            (error: unknown) =>
                error instanceof RentnerPdfError
                    ? `${error.code} ${error.details?.['status']}`
                    : String(error),
        )
        return {
            header: text.slice(0, 5),
            title: /\/Title\((Gutschrift [^)]*)\)\/Subject/.exec(text)?.[1],
            embeddedFiles: text.includes('/EmbeddedFiles'),
            refusal,
        }
    } finally {
        await engine.close()
    }
}
