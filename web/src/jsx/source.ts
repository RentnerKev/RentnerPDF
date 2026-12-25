import type { PdfElement, SourceLocation } from './Types/element.types.ts'

// Call sites captured by the development runtime when the JSX transform
// passes no source location (Bun's transpiler). Capturing is cheap; the
// stack is only formatted and parsed when an error or warning needs it.
const callSites = new WeakMap<PdfElement, { stack?: string }>()
let hasCapturedSites = false

// `at name (file:line:column)` or `at file:line:column` (V8, JavaScriptCore),
// `name@file:line:column` (SpiderMonkey).
const framePattern = /^\s*(?:at (?:.*? \()?|.*@)(.+?):(\d+):(\d+)\)?\s*$/

/**
 * Records the caller of `runtime` as the element's JSX source. Without
 * `Error.captureStackTrace` the element simply has no source.
 */
export function captureCallSite(
    element: PdfElement,
    runtime: (...args: never[]) => unknown,
): void {
    if (typeof Error.captureStackTrace !== 'function') return
    const trace: { stack?: string } = {}
    Error.captureStackTrace(trace, runtime)
    callSites.set(element, trace)
    hasCapturedSites = true
}

/** Whether the element's JSX source is known or can be derived. */
export function hasSource(element: PdfElement): boolean {
    return (
        element.source !== undefined ||
        (hasCapturedSites && callSites.has(element))
    )
}

/** The element's JSX source: from the transform or its captured call site. */
export function sourceOf(element: PdfElement): SourceLocation | undefined {
    if (element.source !== undefined) return element.source
    if (!hasCapturedSites) return undefined
    const stack = callSites.get(element)?.stack
    if (stack === undefined) return undefined
    for (const line of stack.split('\n')) {
        const match = framePattern.exec(line)
        if (match === null) continue
        const [, fileName = '', lineNumber = '', columnNumber = ''] = match
        return {
            fileName,
            lineNumber: Number(lineNumber),
            columnNumber: Number(columnNumber),
        }
    }
    return undefined
}

/** Formats a JSX source location as `file:line:column`. */
export function formatSource({
    fileName,
    lineNumber,
    columnNumber,
}: SourceLocation): string {
    return columnNumber === undefined
        ? `${fileName}:${lineNumber}`
        : `${fileName}:${lineNumber}:${columnNumber}`
}
