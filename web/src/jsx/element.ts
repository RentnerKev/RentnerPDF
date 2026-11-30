import type {
    Component,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './Types/element.ts'

const ELEMENT = Symbol.for('rentnerpdf.element')

/** Creates a lazy element; the JSX runtimes call this for every tag. */
export function createElement<P extends object>(
    type: Component<P>,
    props: P,
    source?: SourceLocation,
): PdfElement {
    return source === undefined
        ? { $$typeof: ELEMENT, type, props }
        : { $$typeof: ELEMENT, type, props, source }
}

/** Whether a value is an element created by JSX or `jsx()`. */
export function isElement(value: unknown): value is PdfElement {
    return (
        typeof value === 'object' &&
        value !== null &&
        '$$typeof' in value &&
        value.$$typeof === ELEMENT
    )
}

/** Groups children without adding a node (`<>…</>`). */
export function Fragment(props: { readonly children?: PdfNode }): PdfNode {
    return props.children
}
