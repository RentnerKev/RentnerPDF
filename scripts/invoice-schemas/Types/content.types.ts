/**
 * The lexical checks of a simple value. The string types and anyURI are
 * not checked: every string that XML allows is a valid xs:string,
 * xs:normalizedString or xs:token, and Xerces accepts almost every string as
 * an anyURI.
 */
export type Lexical =
    | 'Text'
    | 'Decimal'
    | 'Date'
    | 'DateTime'
    | 'Time'
    | 'Boolean'
    | 'Base64'
    | 'Language'
    | 'Code3'

export interface SimpleValue {
    readonly lexical: Lexical
    /** The built-in type that the value derives from. */
    readonly builtin: string
}

export interface Attribute {
    readonly name: string
    readonly value: SimpleValue
    readonly required: boolean
    readonly fixed?: string
}

export interface Declaration {
    readonly namespace: string
    readonly name: string
    readonly type: string
}

export interface Particle {
    readonly element: Declaration
    readonly min: 0 | 1
    readonly unbounded: boolean
}

export type Content =
    | { readonly kind: 'sequence' | 'choice'; readonly particles: Particle[] }
    | { readonly kind: 'any' }
    | {
          readonly kind: 'simple'
          readonly value: SimpleValue
          readonly attributes: Attribute[]
      }
