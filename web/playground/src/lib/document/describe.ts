import { labelLocation } from './locations.ts'
import type {
    KeyedProblemView,
    Problem,
    ProblemView,
} from './Types/problems.types.ts'

function defined(lines: readonly (string | undefined)[]): string[] {
    return lines.filter((line): line is string => line !== undefined)
}

function located(problem: Problem): Pick<ProblemView, 'location'> {
    return problem.location === undefined
        ? {}
        : { location: labelLocation(problem.location) }
}

/** The label, tone, detail lines and location of a problem. */
function describeProblem(problem: Problem): ProblemView {
    switch (problem.kind) {
        case 'syntax':
        case 'build':
            return {
                label:
                    problem.kind === 'syntax' ? 'Syntax error' : 'Build error',
                tone: 'error',
                message: problem.message,
                details: [],
                ...located(problem),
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
                ...located(problem),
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
                ...located(problem),
            }
        case 'diagnostic':
            return {
                label: problem.reason,
                tone: 'info',
                message: problem.message,
                details: [`page ${problem.pageIndex + 1}, at ${problem.path}`],
                ...located(problem),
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
