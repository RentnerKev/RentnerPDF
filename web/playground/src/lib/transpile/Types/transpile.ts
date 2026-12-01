/** A syntax error in the editor's source; line and column count from 1. */
export interface TranspileError {
    readonly message: string
    readonly line?: number
    readonly column?: number
}

/**
 * The response of the local server's `POST /api/transpile`: the source as
 * an ES module with the own JSX runtime, or its syntax errors.
 */
export type TranspileResult =
    | { readonly ok: true; readonly code: string }
    | { readonly ok: false; readonly errors: readonly TranspileError[] }
