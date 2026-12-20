import type { XmlInvoiceLimits } from './xml-invoice.ts'

/** The limits of the XML reader, each one set. */
export type XmlLimits = Required<XmlInvoiceLimits>

/** Why the XML reader refused its input. */
export type XmlErrorReason = 'encoding' | 'doctype' | 'limit' | 'syntax'

export interface XmlAttribute {
    /** The qualified name as written, for example `currencyID` or `xmlns:ram`. */
    readonly name: string
    readonly localName: string
    /** The namespace URI, or '' for an attribute without a prefix. */
    readonly namespace: string
    /** The normalized value with its references resolved. */
    readonly value: string
}

export interface XmlElement {
    /** The qualified name as written, for example `ram:ID`. */
    readonly name: string
    readonly localName: string
    /** The namespace URI, or '' for an element in no namespace. */
    readonly namespace: string
    readonly attributes: readonly XmlAttribute[]
    readonly children: readonly XmlElement[]
    /**
     * The character data directly in the element, CDATA sections included
     * and references resolved, without the text of its children.
     */
    readonly text: string
    readonly parent: XmlElement | undefined
    /** One-based position among the siblings with the same namespace and local name. */
    readonly index: number
    /** One-based line of the start tag. */
    readonly line: number
    /** One-based column of the `<` of the start tag, in UTF-16 code units. */
    readonly column: number
}
