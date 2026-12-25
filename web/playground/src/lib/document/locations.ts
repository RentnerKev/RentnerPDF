import type { SourceLocation } from '@rentnerkev/pdf'
import type {
    DocumentOrigin,
    LabeledLocation,
    ProblemLocation,
} from './Types/problems.types.ts'

/** An element's JSX source (development runtime) as a problem location. */
export function sourceLocation(
    source: SourceLocation | undefined,
): ProblemLocation | undefined {
    return source === undefined
        ? undefined
        : {
              file: source.fileName,
              line: source.lineNumber,
              ...(source.columnNumber === undefined
                  ? {}
                  : { column: source.columnNumber }),
          }
}

function escape(text: string): string {
    return text.replaceAll(/[$()*+.?[\\\]^{|}]/g, '\\$&')
}

/**
 * The first frame of `stack` inside the document's module: V8 writes
 * `at name (url:line:column)`, SpiderMonkey and JavaScriptCore
 * `name@url:line:column`. The transpiler keeps the module's lines, so the
 * frame's line is the source line; its column may be shifted by removed
 * types and is left out.
 */
export function stackLocation(
    stack: string | undefined,
    origin: DocumentOrigin | undefined,
): ProblemLocation | undefined {
    if (stack === undefined || origin?.url === undefined) return undefined
    const frame = new RegExp(`${escape(origin.url)}:(\\d+):\\d+`).exec(stack)
    const line = Number(frame?.[1])
    return Number.isInteger(line) && line > 0
        ? { file: origin.file, line }
        : undefined
}

// `in Name (at file:line)` or `in Name (at file:line:column)`, innermost first.
const componentFrame = /\(at (.+?):(\d+)(?::(\d+))?\)\s*$/m

/** The innermost component of a component stack that has a JSX source. */
export function componentStackLocation(
    componentStack: string | undefined,
): ProblemLocation | undefined {
    const match =
        componentStack === undefined
            ? null
            : componentFrame.exec(componentStack)
    if (match === null) return undefined
    const [, file = '', line = '', column] = match
    return {
        file,
        line: Number(line),
        ...(column === undefined ? {} : { column: Number(column) }),
    }
}

/** `invoice.tsx:12` or `invoice.tsx:12:5`. */
export function labelLocation(location: ProblemLocation): LabeledLocation {
    return {
        ...location,
        label:
            location.column === undefined
                ? `${location.file}:${location.line}`
                : `${location.file}:${location.line}:${location.column}`,
    }
}
