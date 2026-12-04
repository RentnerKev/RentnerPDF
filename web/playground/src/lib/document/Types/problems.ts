/**
 * Where a problem is: a document file as the playground names it (the
 * example's file name, or an app file's path below its app) and a line and
 * column counted from 1.
 */
export interface ProblemLocation {
    readonly file: string
    readonly line: number
    readonly column?: number
}

/** The module a document came from, to locate the errors it throws. */
export interface DocumentOrigin {
    /** The file the module was compiled from. */
    readonly file: string
    /**
     * The URL the page imported the module from. Its lines are the lines of
     * `file`, so stack frames at this URL locate thrown errors. Absent for
     * bundled app files, whose lines differ.
     */
    readonly url?: string
}

/**
 * A syntax error from the transpiler, or an error of the development
 * server's build of an app file (also an unresolved import).
 */
export interface SyntaxProblem {
    readonly kind: 'syntax' | 'build'
    readonly message: string
    readonly location?: ProblemLocation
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
    readonly location?: ProblemLocation
}

/** A render or theme warning, for example an unknown class. */
export interface WarningProblem {
    readonly kind: 'warning'
    readonly code: string
    readonly message: string
    readonly path?: string
    readonly className?: string
    readonly suggestion?: string
    readonly location?: ProblemLocation
}

/** A wrap diagnostic: why content moved to another page. */
export interface DiagnosticProblem {
    readonly kind: 'diagnostic'
    readonly reason: string
    readonly message: string
    readonly path: string
    /** Page index from 0. */
    readonly pageIndex: number
    readonly location?: ProblemLocation
}

export type Problem =
    SyntaxProblem | ErrorProblem | WarningProblem | DiagnosticProblem

/** A problem location with its text, for example `invoice.tsx:12:5`. */
export interface LabeledLocation extends ProblemLocation {
    readonly label: string
}

/** How the problems panel shows one problem. */
export interface ProblemView {
    readonly label: string
    readonly tone: 'error' | 'warning' | 'info'
    readonly message: string
    /** IR path, class and suggestion lines. */
    readonly details: readonly string[]
    /** Component stack of an error, innermost first. */
    readonly stack?: string
    /** Where to look in the document; the panel links it to the editor. */
    readonly location?: LabeledLocation
}

export interface KeyedProblemView extends ProblemView {
    readonly key: string
}
