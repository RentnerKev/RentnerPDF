import {
    type Component,
    ELEMENT,
    Fragment,
    type PdfElement,
    type PdfNode,
} from './element.ts'

/** Automatic JSX runtime entry (`jsxImportSource: '@rentnerkev/pdf'`). */
export function jsx(
    type: Component,
    props: Record<string, unknown>,
    _key?: string,
): PdfElement {
    return { $$typeof: ELEMENT, type, props }
}

export const jsxs = jsx

export { Fragment }

// TypeScript resolves the JSX namespace from the runtime module.
// oxlint-disable-next-line typescript/no-namespace
export declare namespace JSX {
    type Element = PdfElement
    type ElementType = (props: never) => PdfNode | Promise<PdfNode>
    interface ElementChildrenAttribute {
        children: unknown
    }
    interface IntrinsicAttributes {
        key?: string | number | bigint | null
    }
    type IntrinsicElements = Record<never, never>
}
