import type {
    KeyedProblemView,
    Problem,
    ProblemView,
} from './Types/problems.ts'

const defined = (lines: readonly (string | undefined)[]): string[] =>
    lines.filter((line): line is string => line !== undefined)

/** The label, tone and detail lines of a problem. */
export function describeProblem(problem: Problem): ProblemView {
    switch (problem.kind) {
        case 'syntax':
            return {
                label: 'Syntax error',
                tone: 'error',
                message: problem.message,
                details: defined([
                    problem.line === undefined
                        ? undefined
                        : `line ${problem.line}, column ${problem.column ?? 1}`,
                ]),
            }
        case 'error':
            return {
                label: problem.code ?? 'Error',
                tone: 'error',
                message: problem.message,
                details: defined([
                    problem.path === undefined
                        ? undefined
                        : `at ${problem.path}`,
                ]),
                ...(problem.componentStack === undefined
                    ? {}
                    : { stack: problem.componentStack.trim() }),
            }
        case 'warning':
            return {
                label: problem.code,
                tone: 'warning',
                message: problem.message,
                details: defined([
                    problem.path === undefined
                        ? undefined
                        : `at ${problem.path}`,
                    problem.className === undefined
                        ? undefined
                        : `class ${problem.className}${problem.suggestion === undefined ? '' : `, did you mean ${problem.suggestion}?`}`,
                ]),
            }
        case 'diagnostic':
            return {
                label: problem.reason,
                tone: 'info',
                message: problem.message,
                details: [`page ${problem.pageIndex + 1}, at ${problem.path}`],
            }
    }
}

/** Repeated identical rows keep separate identities within their group. */
export function describeProblems(
    problems: readonly Problem[],
): KeyedProblemView[] {
    const occurrences = new Map<string, number>()
    return problems.map((problem) => {
        const view = describeProblem(problem)
        const identity = JSON.stringify(view)
        const occurrence = (occurrences.get(identity) ?? 0) + 1
        occurrences.set(identity, occurrence)
        return { ...view, key: `${identity}:${occurrence}` }
    })
}
