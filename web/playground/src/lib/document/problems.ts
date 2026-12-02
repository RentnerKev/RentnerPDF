import {
    RentnerPdfError,
    type RenderResult,
    type RenderWarning,
} from '@rentnerkev/pdf'
import type { TranspileError } from '../transpile/Types/transpile.ts'
import type { ErrorProblem, Problem } from './Types/problems.ts'

/** The transpiler's syntax errors as problems. */
export const syntaxProblems = (errors: readonly TranspileError[]): Problem[] =>
    errors.map((error) => ({ kind: 'syntax', ...error }))

const componentStackOf = (error: Error): string | undefined => {
    const stack: unknown = (error as { componentStack?: unknown })
        .componentStack
    return typeof stack === 'string' && stack.trim() !== '' ? stack : undefined
}

/** A thrown value as a problem, with the `RentnerPdfError` fields. */
export function errorProblem(error: unknown): ErrorProblem {
    if (!(error instanceof Error)) {
        return { kind: 'error', message: String(error) }
    }
    const componentStack = componentStackOf(error)
    const base: ErrorProblem = {
        kind: 'error',
        message: error.message,
        ...(componentStack === undefined ? {} : { componentStack }),
    }
    if (!(error instanceof RentnerPdfError)) return base
    return {
        ...base,
        code: error.code,
        ...(error.path === undefined ? {} : { path: error.path }),
    }
}

const warningProblem = (warning: RenderWarning): Problem => ({
    kind: 'warning',
    code: warning.code,
    message: warning.message,
    ...(warning.path === undefined ? {} : { path: warning.path }),
    ...(warning.className === undefined
        ? {}
        : { className: warning.className }),
    ...(warning.suggestion === undefined
        ? {}
        : { suggestion: warning.suggestion }),
})

/** Render warnings, then wrap diagnostics. */
export const resultProblems = (
    result: Pick<RenderResult, 'warnings' | 'diagnostics'>,
): Problem[] => [
    ...result.warnings.map(warningProblem),
    ...result.diagnostics.map((diagnostic): Problem => ({
        kind: 'diagnostic',
        reason: diagnostic.reason,
        message: diagnostic.message,
        path: diagnostic.path,
        pageIndex: diagnostic.pageIndex,
    })),
]
