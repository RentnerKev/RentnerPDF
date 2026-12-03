/** A syntax error from the transpiler. */
export interface SyntaxProblem {
    readonly kind: 'syntax'
    readonly message: string
    readonly line?: number
    readonly column?: number
}

/** An error thrown while loading or rendering the document. */
export interface ErrorProblem {
    readonly kind: 'error'
    readonly message: string
    /** `RentnerPdfError` code, for example `INVALID_DOCUMENT`. */
    readonly code?: string
    /** IR path of the node, for example `pages[0].children[2]`. */
    readonly path?: string
    readonly componentStack?: string
}

/** A render or theme warning, for example an unknown class. */
export interface WarningProblem {
    readonly kind: 'warning'
    readonly code: string
    readonly message: string
    readonly path?: string
    readonly className?: string
    readonly suggestion?: string
}

/** A wrap diagnostic: why content moved to another page. */
export interface DiagnosticProblem {
    readonly kind: 'diagnostic'
    readonly reason: string
    readonly message: string
    readonly path: string
    /** Page index from 0. */
    readonly pageIndex: number
}

export type Problem =
    SyntaxProblem | ErrorProblem | WarningProblem | DiagnosticProblem

/** How the problems panel shows one problem. */
export interface ProblemView {
    readonly label: string
    readonly tone: 'error' | 'warning' | 'info'
    readonly message: string
    /** Location, class and suggestion lines. */
    readonly details: readonly string[]
    /** Component stack of an error, innermost first. */
    readonly stack?: string
}

export interface KeyedProblemView extends ProblemView {
    readonly key: string
}
