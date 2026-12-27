import type { propertyNames } from '../property-names.ts'

/** The components whose properties are checked. */
export type ComponentName = keyof typeof propertyNames

/** Properties that an element has and its component does not know. */
export interface UnknownProperties {
    readonly component: ComponentName
    readonly names: readonly string[]
}

/** Unknown properties with the path of their element in the document. */
export interface UnknownElement extends UnknownProperties {
    readonly path: string
}
