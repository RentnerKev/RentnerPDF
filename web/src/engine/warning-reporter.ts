// `onWarning`, and the warnings in the console during development. A warning
// can contain characters of the document, so nothing is logged unless
// `NODE_ENV` says `development`.
import { location } from './errors.ts'
import type { RenderWarning } from './Types/render-result.types.ts'
import type {
    OnWarning,
    WarningReporter,
} from './Types/warning-reporter.types.ts'

function isDevelopment(): boolean {
    try {
        // Written out, because bundlers replace exactly this expression.
        return process.env.NODE_ENV === 'development'
    } catch {
        // A browser without a bundler has no `process`.
        return false
    }
}

function logLine({
    code,
    message,
    path,
    source,
    className,
    suggestion,
}: RenderWarning): string {
    const subject = className === undefined ? '' : `\`${className}\`: `
    const hint =
        suggestion === undefined ? '' : `; did you mean \`${suggestion}\`?`
    const at = location(path, source)
    return `RentnerPDF ${code}: ${subject}${message}${hint}${at === undefined ? '' : ` (at ${at})`}`
}

function checked(onWarning: OnWarning | undefined): OnWarning | undefined {
    if (onWarning !== undefined && typeof onWarning !== 'function') {
        throw new TypeError('onWarning must be a function')
    }
    return onWarning
}

/** The reporter of one engine, whose options have `engineCallback`. */
export function warningReporter(
    engineCallback: OnWarning | undefined,
): WarningReporter {
    checked(engineCallback)
    const logged = new Set<string>()
    function log(warning: RenderWarning): void {
        const line = logLine(warning)
        if (logged.has(line)) return
        logged.add(line)
        console.warn(line)
    }
    const fallback = isDevelopment() ? log : undefined
    return (onWarning, returned = false) => {
        const callback =
            checked(onWarning) ??
            engineCallback ??
            (returned ? undefined : fallback)
        return (
            callback &&
            ((warnings) => {
                for (const warning of warnings) callback(warning)
            })
        )
    }
}
