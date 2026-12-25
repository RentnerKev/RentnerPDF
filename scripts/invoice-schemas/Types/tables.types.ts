import type { SchemaSet } from '../schema-set.ts'

export interface Syntax {
    /** The module under core/src/invoice/validate/structure/. */
    readonly module: string
    readonly title: string
    /** The schema files of the root elements. */
    readonly files: readonly string[]
    /** The name of the constant of each root element's type, and the element. */
    readonly roots: readonly (readonly [constant: string, element: string])[]
    /** The prefix of each namespace for messages, in the order of the tags. */
    readonly namespaces: readonly (readonly [prefix: string, uri: string])[]
}

export interface ElementEntry {
    readonly namespace: number
    readonly name: string
    readonly words: readonly string[]
    readonly type: number
    index: number
}

export interface Tables {
    readonly syntax: Syntax
    readonly set: SchemaSet
    readonly roots: readonly (readonly [constant: string, type: number])[]
    readonly types: readonly string[]
    readonly elements: readonly ElementEntry[]
    readonly elementBits: number
    readonly particles: readonly number[]
    readonly attributes: readonly string[]
    readonly attributeNames: readonly string[]
    readonly fixed: readonly string[]
}
