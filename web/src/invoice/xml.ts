export const xmlDeclaration = '<?xml version="1.0" encoding="UTF-8"?>\n'
export const en16931Guideline = 'urn:cen.eu:en16931:2017'
export const xrechnungGuideline =
    'urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0'
export const billingProcess = 'urn:fdc:peppol.eu:2017:poacc:billing:01:1.0'

function escapeXml(value: string): string {
    return value
        .replaceAll('&', '&amp;')
        .replaceAll('<', '&lt;')
        .replaceAll('>', '&gt;')
        .replaceAll('"', '&quot;')
        .replaceAll("'", '&apos;')
        .replaceAll('\r', '&#13;')
}

function openingTag(
    name: string,
    attributes: Readonly<Record<string, string>>,
): string {
    const encoded = Object.entries(attributes).map(([attribute, value]) => {
        const escaped = escapeXml(value)
            .replaceAll('\t', '&#9;')
            .replaceAll('\n', '&#10;')
        return ` ${attribute}="${escaped}"`
    })
    return `<${name}${encoded.join('')}`
}

export function xmlText(
    name: string,
    value: string | undefined,
    attributes: Readonly<Record<string, string>> = {},
): string {
    if (value === undefined) return ''

    return `${openingTag(name, attributes)}>${escapeXml(value)}</${name}>`
}

export function xmlGroup(
    name: string,
    children: readonly string[],
    attributes: Readonly<Record<string, string>> = {},
): string {
    const content = children.join('')
    const opening = openingTag(name, attributes)
    return content ? `${opening}>${content}</${name}>` : `${opening}/>`
}
