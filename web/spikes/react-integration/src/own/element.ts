/** Brand of own-runtime elements (distinguishes them from plain objects). */
export const ELEMENT = Symbol.for('rentnerpdf.element')

/** Source location recorded by the dev runtime. */
export interface SourceLocation {
    readonly fileName: string
    readonly lineNumber: number
    readonly columnNumber?: number
}

/** A function component of the own runtime; `async` components are allowed. */
export type Component<P = never> = (props: P) => PdfNode | Promise<PdfNode>

/**
 * A lazy element: JSX only records type and props; components run later,
 * inside `render()`, which allows async components and context.
 */
export interface PdfElement {
    readonly $$typeof: typeof ELEMENT
    readonly type: Component
    readonly props: Readonly<Record<string, unknown>>
    readonly source?: SourceLocation
}

/** Anything a component may return or pass as children. */
export type PdfNode =
    | PdfElement
    | string
    | number
    | bigint
    | boolean
    | null
    | undefined
    | Promise<PdfNode>
    | readonly PdfNode[]

export function isElement(value: unknown): value is PdfElement {
    return (
        typeof value === 'object' &&
        value !== null &&
        (value as { $$typeof?: unknown }).$$typeof === ELEMENT
    )
}

/** Fragments are ordinary components that return their children. */
export function Fragment(props: { children?: PdfNode }): PdfNode {
    return props.children
}
