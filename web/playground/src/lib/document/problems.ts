import {
    RentnerPdfError,
    type RenderResult,
    type RenderWarning,
} from '@rentnerkev/pdf'
import type { AppFileError } from '../dev/Types/dev-server.types.ts'
import type { TranspileError } from '../transpile/Types/transpile.types.ts'
import {
    componentStackLocation,
    sourceLocation,
    stackLocation,
} from './locations.ts'
import type {
    DocumentOrigin,
    ErrorProblem,
    Problem,
    ProblemLocation,
} from './Types/problems.types.ts'

function withLocation(location: ProblemLocation | undefined) {
    return location === undefined ? {} : { location }
}

/** A transpiler or bundler error, located in its own file or in `file`. */
function compileProblem(
    kind: 'syntax' | 'build',
    error: TranspileError | AppFileError,
    file: string,
): Problem {
    const { message, line, column } = error
    const errorFile = 'file' in error ? error.file : undefined
    return {
        kind,
        message,
        ...withLocation(
            line === undefined
                ? undefined
                : {
                      file: errorFile ?? file,
                      line,
                      ...(column === undefined ? {} : { column }),
                  },
        ),
    }
}

/** The transpiler's syntax errors in `file` as problems. */
export function syntaxProblems(
    errors: readonly TranspileError[],
    file: string,
): Problem[] {
    return errors.map((error) => compileProblem('syntax', error, file))
}

/** An app file's build errors as problems; `file` is the app file's label. */
export function buildProblems(
    errors: readonly AppFileError[],
    file: string,
): Problem[] {
    return errors.map((error) => compileProblem('build', error, file))
}

function componentStackOf(error: Error): string | undefined {
    const stack: unknown = (error as { componentStack?: unknown })
        .componentStack
    return typeof stack === 'string' && stack.trim() !== '' ? stack : undefined
}

/**
 * A thrown value as a problem, with the `RentnerPdfError` fields. Its
 * location is the offending element's JSX source, else the line of the
 * document's module that threw, else the innermost component with a source.
 */
export function errorProblem(
    error: unknown,
    origin?: DocumentOrigin,
): ErrorProblem {
    if (!(error instanceof Error)) {
        return { kind: 'error', message: String(error) }
    }
    const componentStack = componentStackOf(error)
    const base = {
        kind: 'error',
        message: error.message,
        ...(componentStack === undefined ? {} : { componentStack }),
    } as const
    const thrownAt =
        stackLocation(error.stack, origin) ??
        componentStackLocation(componentStack)
    if (!(error instanceof RentnerPdfError)) {
        return { ...base, ...withLocation(thrownAt) }
    }
    return {
        ...base,
        code: error.code,
        ...(error.path === undefined ? {} : { path: error.path }),
        ...withLocation(sourceLocation(error.source) ?? thrownAt),
    }
}

function warningProblem(warning: RenderWarning): Problem {
    return {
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
        ...withLocation(sourceLocation(warning.source)),
    }
}

/** Render warnings, then wrap diagnostics. */
export function resultProblems(
    result: Pick<RenderResult, 'warnings' | 'diagnostics'>,
): Problem[] {
    return [
        ...result.warnings.map(warningProblem),
        ...result.diagnostics.map((diagnostic): Problem => ({
            kind: 'diagnostic',
            reason: diagnostic.reason,
            message: diagnostic.message,
            path: diagnostic.path,
            pageIndex: diagnostic.pageIndex,
            ...withLocation(sourceLocation(diagnostic.source)),
        })),
    ]
}
