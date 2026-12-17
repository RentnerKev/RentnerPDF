import type {
    InvoiceReading,
    InvoiceSummary,
    InvoiceSummaryParty,
} from './Types/summary.ts'

// The package also typechecks without the DOM library.
interface XmlElement {
    readonly localName: string
    readonly namespaceURI: string | null
    readonly textContent: string | null
    readonly children: ArrayLike<XmlElement>
    getAttribute(name: string): string | null
}

interface XmlDocument {
    readonly documentElement: XmlElement | null
    getElementsByTagName(name: string): ArrayLike<XmlElement>
}

const browser = globalThis as unknown as {
    readonly DOMParser: new () => {
        parseFromString(xml: string, type: 'application/xml'): XmlDocument
    }
    /** Throws for an encoding that it does not know. */
    readonly TextDecoder: new (
        encoding: string,
        options: { readonly fatal: boolean },
    ) => { decode(bytes: Uint8Array): string }
}

const invoiceNamespace =
    'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100'

/** What a profile identifier contains, the more specific ones first. */
const profiles: readonly (readonly [RegExp, string])[] = [
    [/xrechnung/i, 'XRECHNUNG'],
    [/:extended$/i, 'EXTENDED'],
    [/:minimum$/i, 'MINIMUM'],
    [/:basic-?wl$/i, 'BASIC WL'],
    [/:basic$/i, 'BASIC'],
    [/^urn:cen\.eu:en16931:2017$/i, 'EN 16931'],
]

function decodeXml(bytes: Uint8Array): string {
    const [first, second] = bytes
    const declared = /^[^>]*\sencoding\s*=\s*["']([\w.:-]+)/.exec(
        String.fromCharCode(...bytes.subarray(0, 128)),
    )
    const encoding =
        first === 0xfe && second === 0xff
            ? 'utf-16be'
            : first === 0xff && second === 0xfe
              ? 'utf-16le'
              : (declared?.[1] ?? 'utf-8')
    return new browser.TextDecoder(encoding, { fatal: true }).decode(bytes)
}

function parseXml(bytes: Uint8Array): XmlElement | undefined {
    try {
        const xml = decodeXml(bytes)
        // Invoices need no document type, and its entities can grow.
        if (xml.includes('<!DOCTYPE')) return undefined
        const document = new browser.DOMParser().parseFromString(
            xml,
            'application/xml',
        )
        return document.getElementsByTagName('parsererror').length
            ? undefined
            : (document.documentElement ?? undefined)
    } catch {
        return undefined
    }
}

const childrenOf = (
    parent: XmlElement | undefined,
    name: string,
): XmlElement[] =>
    parent
        ? Array.from(parent.children).filter(
              (element) => element.localName === name,
          )
        : []

const find = (parent: XmlElement | undefined, ...names: readonly string[]) =>
    names.reduce((element, name) => childrenOf(element, name)[0], parent)

const text = (parent: XmlElement | undefined, ...names: readonly string[]) =>
    find(parent, ...names)?.textContent?.trim() || undefined

/** Format 102 of UN/CEFACT, the only one in these invoices, is YYYYMMDD. */
const isoDate = (date: string | undefined) =>
    date?.replace(/^(\d{4})(\d{2})(\d{2})$/, '$1-$2-$3')

function readParty(party: XmlElement | undefined): InvoiceSummaryParty {
    const address = find(party, 'PostalTradeAddress')
    const registration = (scheme: string) => {
        for (const entry of childrenOf(party, 'SpecifiedTaxRegistration')) {
            const id = find(entry, 'ID')
            if (id?.getAttribute('schemeID') === scheme) return text(id)
        }
        return undefined
    }
    return {
        name: text(party, 'Name'),
        vatId: registration('VA'),
        taxRegistrationId: registration('FC'),
        address: {
            line1: text(address, 'LineOne'),
            line2: text(address, 'LineTwo'),
            postalCode: text(address, 'PostcodeCode'),
            city: text(address, 'CityName'),
            countryCode: text(address, 'CountryID'),
        },
    }
}

function readSummary(invoice: XmlElement): InvoiceSummary {
    const profile = text(
        invoice,
        'ExchangedDocumentContext',
        'GuidelineSpecifiedDocumentContextParameter',
        'ID',
    )
    const header = find(invoice, 'ExchangedDocument')
    const trade = find(invoice, 'SupplyChainTradeTransaction')
    const agreement = find(trade, 'ApplicableHeaderTradeAgreement')
    const settlement = find(trade, 'ApplicableHeaderTradeSettlement')
    const currency = text(settlement, 'InvoiceCurrencyCode')
    const totals = find(
        settlement,
        'SpecifiedTradeSettlementHeaderMonetarySummation',
    )
    // A second one can repeat the VAT in the currency of the tax office.
    const taxTotals = childrenOf(totals, 'TaxTotalAmount')
    const taxTotal =
        taxTotals.find(
            (amount) => amount.getAttribute('currencyID') === currency,
        ) ?? taxTotals[0]
    return {
        profile:
            profiles.find(([pattern]) => pattern.test(profile ?? ''))?.[1] ??
            profile,
        number: text(header, 'ID'),
        typeCode: text(header, 'TypeCode'),
        issueDate: isoDate(text(header, 'IssueDateTime', 'DateTimeString')),
        currency,
        seller: readParty(find(agreement, 'SellerTradeParty')),
        buyer: readParty(find(agreement, 'BuyerTradeParty')),
        totals: {
            taxExclusive: text(totals, 'TaxBasisTotalAmount'),
            taxTotal: text(taxTotal),
            taxInclusive: text(totals, 'GrandTotalAmount'),
            prepaid: text(totals, 'TotalPrepaidAmount'),
            payableAmount: text(totals, 'DuePayableAmount'),
        },
    }
}

/**
 * Reads the XML of Factur-X and of ZUGFeRD 2.0 and later in a browser. The
 * values are not checked against the rules of the profile.
 */
export function readCii(bytes: Uint8Array): InvoiceReading {
    const root = parseXml(bytes)
    if (!root) return { status: 'unreadable' }
    return root.localName === 'CrossIndustryInvoice' &&
        root.namespaceURI === invoiceNamespace
        ? { status: 'ready', summary: readSummary(root) }
        : { status: 'unsupported' }
}
