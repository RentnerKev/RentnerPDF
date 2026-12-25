/** Where a JSX element was written; recorded by the development JSX runtime. */
export interface SourceLocation {
    readonly fileName: string
    readonly lineNumber: number
    readonly columnNumber?: number
}

/** A JSX key. RentnerPDF accepts keys for React compatibility and ignores them. */
export type Key = string | number | bigint

/**
 * A function component. Components run lazily while a document renders, so
 * they may be `async` and may read context with `useContext`.
 */
export type Component<P> = (props: P) => PdfNode | Promise<PdfNode>

/**
 * A lazy element: JSX only records the component and its props. Components
 * run when the document renders (`engine.render`, `render`, `renderToIr`).
 */
export interface PdfElement {
    readonly $$typeof: symbol
    readonly type: Component<never>
    readonly props: object
    /** JSX source location; set by the development runtime only. */
    readonly source?: SourceLocation
}

/**
 * Anything a component may return or pass as children. `null`, `undefined`
 * and booleans render nothing; promises are awaited by `render()`.
 */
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
