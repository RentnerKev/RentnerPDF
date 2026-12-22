// Invoice XML for each verdict of the validation in the invoice tab.
import { fixture } from '../../../fixtures.ts'

const text = (path: string) => new TextDecoder().decode(fixture(path))

/** Factur-X EN 16931 without findings. */
export const validXml = (): string => text('zugferd/factur-x.xml')

/**
 * An XRechnung whose item names an identifier scheme outside ISO 6523:
 * valid with the warning BR-CL-21 for BT-157-1.
 */
export const warningXml = (): string =>
    text('e-invoices/validation/document-allowance.xrechnung.cii.xml').replace(
        '<ram:Name>Consulting</ram:Name>',
        '<ram:GlobalID schemeID="0000">4000001000005</ram:GlobalID><ram:Name>Consulting</ram:Name>',
    )

/**
 * An XRechnung credit note in UBL with the errors UBL-SR-46, UBL-SR-47 and
 * BR-CO-03 (BT-7, BT-8) and the warning BR-51 (BT-87).
 */
export const invalidXml = (): string =>
    text('e-invoices/all-fields-credit-note.ubl.xml')

/** Factur-X MINIMUM, which does not conform to EN 16931. */
export const minimumXml = (): string =>
    validXml().replace('urn:cen.eu:en16931:2017', 'urn:factur-x.eu:1p0:minimum')

/** Factur-X EXTENDED, whose rules beyond EN 16931 stay unchecked. */
export const extendedXml = (): string =>
    validXml().replace(
        'urn:cen.eu:en16931:2017',
        'urn:cen.eu:en16931:2017#conformant#urn:factur-x.eu:1p0:extended',
    )

/** The EXTENDED one with an element that CII D16B does not have. */
export const newerXml = (): string =>
    extendedXml().replace(
        /(<ram:SpecifiedTradeProduct>\s*)(<ram:Name>)/,
        '$1<ram:ModelID>M-1</ram:ModelID>$2',
    )
