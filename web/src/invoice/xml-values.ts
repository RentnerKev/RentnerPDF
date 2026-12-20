// Finding the elements of an invoice and turning them into located values.
import type {
    XmlInvoiceAllowanceCharge,
    XmlInvoiceAmount,
    XmlInvoiceBinaryObject,
    XmlInvoiceClassification,
    XmlInvoiceDate,
    XmlInvoiceIdentifier,
    XmlInvoiceLocation,
    XmlInvoiceProfile,
    XmlInvoiceQuantity,
    XmlInvoiceValue,
} from './Types/xml-invoice.ts'
import type { XmlElement } from './Types/xml-reader.ts'

const outerSpace = /^[ \t\n\r]+|[ \t\n\r]+$/g
const paths = new WeakMap<XmlElement, string>()

function pathOf(element: XmlElement): string {
    let path = paths.get(element)
    if (path === undefined) {
        path = `${element.parent === undefined ? '' : pathOf(element.parent)}/${element.name}[${element.index}]`
        paths.set(element, path)
    }
    return path
}

export const locationOf = (element: XmlElement): XmlInvoiceLocation => ({
    line: element.line,
    column: element.column,
    path: pathOf(element),
})

/** The value of an element, or undefined without one. */
export function valueOf(
    element: XmlElement | undefined,
): XmlInvoiceValue | undefined {
    if (element === undefined) return undefined
    const { text, line, column } = element
    return {
        value: text.replace(outerSpace, ''),
        text,
        line,
        column,
        path: pathOf(element),
    }
}

/** The value of an attribute without a prefix. */
export function attributeOf(
    element: XmlElement | undefined,
    localName: string,
): XmlInvoiceValue | undefined {
    const attribute = element?.attributes.find(
        (candidate) =>
            candidate.localName === localName && candidate.namespace === '',
    )
    if (element === undefined || attribute === undefined) return undefined
    return {
        value: attribute.value.replace(outerSpace, ''),
        text: attribute.value,
        line: element.line,
        column: element.column,
        path: `${pathOf(element)}/@${attribute.name}`,
    }
}

export function amountOf(
    element: XmlElement | undefined,
): XmlInvoiceAmount | undefined {
    const value = valueOf(element)
    return value && { ...value, currency: attributeOf(element, 'currencyID') }
}

export function quantityOf(
    element: XmlElement | undefined,
): XmlInvoiceQuantity | undefined {
    const value = valueOf(element)
    return value && { ...value, unitCode: attributeOf(element, 'unitCode') }
}

export function identifierOf(
    element: XmlElement | undefined,
): XmlInvoiceIdentifier | undefined {
    const value = valueOf(element)
    return value && { ...value, scheme: attributeOf(element, 'schemeID') }
}

export function classificationOf(
    element: XmlElement | undefined,
): XmlInvoiceClassification | undefined {
    const value = valueOf(element)
    return (
        value && {
            ...value,
            scheme: attributeOf(element, 'listID'),
            schemeVersion: attributeOf(element, 'listVersionID'),
        }
    )
}

const profiles: readonly (readonly [RegExp, XmlInvoiceProfile])[] = [
    [/xrechnung/i, 'XRECHNUNG'],
    [/:extended$/i, 'EXTENDED'],
    [/:minimum$/i, 'MINIMUM'],
    [/:basic-?wl$/i, 'BASIC WL'],
    [/:basic$/i, 'BASIC'],
    [/^urn:cen\.eu:en16931:2017$/i, 'EN 16931'],
]

/** The known profile that a specification identifier (BT-24) names. */
export const profileOf = (
    specificationId: XmlInvoiceValue | undefined,
): XmlInvoiceProfile | undefined =>
    profiles.find(([pattern]) =>
        pattern.test(specificationId?.value ?? ''),
    )?.[1]

export function binaryObjectOf(
    element: XmlElement | undefined,
): XmlInvoiceBinaryObject | undefined {
    const value = valueOf(element)
    return (
        value && {
            ...value,
            mimeCode: attributeOf(element, 'mimeCode'),
            filename: attributeOf(element, 'filename'),
        }
    )
}

/** A date of UBL (YYYY-MM-DD) or of CII with its format code. */
export function dateOf(
    element: XmlElement | undefined,
): XmlInvoiceDate | undefined {
    const value = valueOf(element)
    if (value === undefined) return undefined
    const format = attributeOf(element, 'format')
    // Format 102 of UN/CEFACT, which EN 16931 requires in CII, is YYYYMMDD.
    const date =
        format?.value === '102'
            ? value.value.replace(/^(\d{4})(\d{2})(\d{2})$/, '$1-$2-$3')
            : value.value
    return { ...value, value: date, format }
}

/** True for the indicator of a charge, as xs:boolean writes it. */
const isCharge = (indicator: XmlInvoiceValue | undefined): boolean =>
    indicator?.value === 'true' || indicator?.value === '1'

/** Allowances and charges apart, each in the order of the XML. */
export function splitCharges(entries: readonly XmlInvoiceAllowanceCharge[]): {
    readonly allowances: readonly XmlInvoiceAllowanceCharge[]
    readonly charges: readonly XmlInvoiceAllowanceCharge[]
} {
    return {
        allowances: entries.filter((entry) => !isCharge(entry.chargeIndicator)),
        charges: entries.filter((entry) => isCharge(entry.chargeIndicator)),
    }
}

/** True if any of the values or groups is there. */
export const hasAny = (values: Readonly<Record<string, unknown>>): boolean =>
    Object.values(values).some((value) => value !== undefined)

type Step = readonly [namespace: string, localName: string]

/**
 * Element lookups by qualified names such as `ram:ID`, whose prefixes the
 * syntax defines; the prefixes of the document do not matter.
 */
export function elementQueries(namespaces: Readonly<Record<string, string>>) {
    const steps = new Map<string, Step>()
    const stepOf = (name: string): Step => {
        let step = steps.get(name)
        if (step === undefined) {
            const [prefix = '', localName = ''] = name.split(':')
            const namespace = namespaces[prefix]
            if (namespace === undefined)
                throw new TypeError(`Unknown prefix in ${name}`)
            step = [namespace, localName]
            steps.set(name, step)
        }
        return step
    }
    const matches =
        ([namespace, localName]: Step) =>
        (element: XmlElement) =>
            element.localName === localName && element.namespace === namespace

    /** The first element along the names. */
    const first = (
        parent: XmlElement | undefined,
        ...names: readonly string[]
    ): XmlElement | undefined =>
        names.reduce<XmlElement | undefined>(
            (element, name) => element?.children.find(matches(stepOf(name))),
            parent,
        )

    /** Every child of the given name of the first element along the path. */
    const all = (
        parent: XmlElement | undefined,
        ...names: readonly string[]
    ): readonly XmlElement[] => {
        const last = names.at(-1)
        const container = first(parent, ...names.slice(0, -1))
        return container === undefined || last === undefined
            ? []
            : container.children.filter(matches(stepOf(last)))
    }

    /** The first element along the names in any of the parents. */
    const firstIn = (
        parents: readonly XmlElement[],
        ...names: readonly string[]
    ): XmlElement | undefined => {
        for (const parent of parents) {
            const found = first(parent, ...names)
            if (found !== undefined) return found
        }
        return undefined
    }

    return { first, all, firstIn }
}
