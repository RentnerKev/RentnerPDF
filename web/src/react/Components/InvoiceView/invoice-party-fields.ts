import type {
    XmlInvoiceAddress,
    XmlInvoiceParty,
} from '../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'
import { field, group } from './invoice-fields.ts'
import {
    countryText,
    identifierText,
    joinedText,
    plainText,
} from './invoice-text.ts'

/** The lines of an address, the country with its name. */
export function addressLines(
    text: ViewerText,
    address: XmlInvoiceAddress | undefined,
) {
    return [
        plainText(address?.line1),
        plainText(address?.line2),
        plainText(address?.line3),
        joinedText(
            ' ',
            plainText(address?.postalCode),
            plainText(address?.city),
        ),
        plainText(address?.subdivision),
        countryText(text, address?.countryCode),
    ]
}

export function partyGroup(
    text: ViewerText,
    title: string,
    party: XmlInvoiceParty | undefined,
) {
    return group(title, [
        field(text('partyName', 'Name'), plainText(party?.name)),
        field(
            text('tradingName', 'Trading name'),
            plainText(party?.tradingName),
        ),
        field(
            text('address', 'Address'),
            ...addressLines(text, party?.address),
        ),
        field(
            text('identifier', 'Identifier'),
            ...(party?.ids ?? []).map((id) => identifierText(text, id)),
        ),
        field(text('vatId', 'VAT ID'), plainText(party?.vatId)),
        field(
            text('taxRegistrationId', 'Tax number'),
            plainText(party?.taxRegistrationId),
        ),
        field(
            text('legalRegistrationId', 'Legal registration'),
            identifierText(text, party?.legalRegistrationId),
        ),
        field(
            text('legalInformation', 'Legal information'),
            plainText(party?.additionalLegalInformation),
        ),
        field(
            text('electronicAddress', 'Electronic address'),
            identifierText(text, party?.electronicAddress),
        ),
        field(
            text('contact', 'Contact'),
            plainText(party?.contact?.name),
            plainText(party?.contact?.telephone),
            plainText(party?.contact?.email),
        ),
    ])
}
