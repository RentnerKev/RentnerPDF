export const xmlDeclaration = '<?xml version="1.0" encoding="UTF-8"?>\n'
export const en16931Guideline = 'urn:cen.eu:en16931:2017'
export const xrechnungGuideline =
    'urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0'
export const billingProcess = 'urn:fdc:peppol.eu:2017:poacc:billing:01:1.0'
/**
 * "Instrument not defined" of UNTDID 4461, for a credit note that does not say
 * how the buyer gets the amount: XRechnung requires payment instructions.
 */
export const openPaymentCode = '1'

const xmlEntities: Readonly<Record<string, string>> = {
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&apos;',
    '\r': '&#13;',
    '\t': '&#9;',
    '\n': '&#10;',
}
const textCharacters = /[&<>"'\r]/g
const attributeCharacters = /[&<>"'\r\t\n]/g
function xmlEntity(character: string): string {
    return xmlEntities[character] ?? character
}

function openingTag(
    name: string,
    attributes?: Readonly<Record<string, string>>,
): string {
    let opening = `<${name}`
    if (attributes !== undefined) {
        for (const [attribute, value] of Object.entries(attributes)) {
            opening += ` ${attribute}="${value.replace(attributeCharacters, xmlEntity)}"`
        }
    }
    return opening
}

export function xmlText(
    name: string,
    value: string | undefined,
    attributes?: Readonly<Record<string, string>>,
): string {
    if (value === undefined) return ''

    return `${openingTag(name, attributes)}>${value.replace(textCharacters, xmlEntity)}</${name}>`
}

export function xmlGroup(
    name: string,
    children: readonly string[],
    attributes?: Readonly<Record<string, string>>,
): string {
    const content = children.join('')
    const opening = openingTag(name, attributes)
    return content ? `${opening}>${content}</${name}>` : `${opening}/>`
}
