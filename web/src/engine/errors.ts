import { formatSource } from '../jsx/source.ts'
import type { SourceLocation } from '../jsx/Types/element.ts'
import { isWarningCode } from './render-result.ts'
import type {
    RentnerPdfErrorCode,
    RentnerPdfErrorOptions,
    SourceLocator,
} from './Types/errors.ts'
import type { RentnerPdfWarningCode } from './Types/render-result.ts'

const codes: ReadonlySet<string> = new Set<RentnerPdfErrorCode>([
    'INVALID_DOCUMENT',
    'FONT_NOT_FOUND',
    'UNSUPPORTED_FONT',
    'UNSUPPORTED_IMAGE',
    'UNSUPPORTED_CLASS',
    'LIMIT_EXCEEDED',
    'INCOMPLETE_RENDER',
    'ABORTED',
    'STANDARD_VIOLATION',
    'INTERNAL',
    'ENGINE_CLOSED',
])

const isCode = (value: string): value is RentnerPdfErrorCode => codes.has(value)

const location = (
    path: string | undefined,
    source: SourceLocation | undefined,
): string | undefined => {
    if (source === undefined) return path
    const file = formatSource(source)
    return path === undefined ? file : `${path}, ${file}`
}

export class RentnerPdfError extends Error {
    override readonly name = 'RentnerPdfError'
    /**
     * JSX source of the offending element. Set when the document was written
     * in JSX and compiled with the development runtime (`jsx-dev-runtime`).
     */
    declare readonly source?: SourceLocation
    /**
     * With `strict: true`, the code of the warning the error was made from:
     * `UNKNOWN_CLASS`, `INVALID_VALUE` or `UNSUPPORTED_CLASS` for an
     * `UNSUPPORTED_CLASS` error, `UNKNOWN_ROLE` or `MISSING_ALT_TEXT` for an
     * `INVALID_DOCUMENT` error, `MISSING_GLYPH` for a `FONT_NOT_FOUND` error.
     */
    declare readonly warning?: RentnerPdfWarningCode
    /**
     * Components that were rendering when the error occurred, innermost
     * first, like React's component stack. Errors thrown by your components
     * get the same property.
     */
    declare componentStack?: string

    constructor(
        readonly code: RentnerPdfErrorCode,
        message: string,
        /** IR path of the offending node, for example `pages[0].children[2]`. */
        readonly path?: string,
        options?: RentnerPdfErrorOptions,
    ) {
        const at = location(path, options?.source)
        super(at === undefined ? message : `${message} (at ${at})`, options)
        if (options?.source !== undefined) {
            Object.defineProperty(this, 'source', {
                value: options.source,
                enumerable: true,
            })
        }
        if (options?.warning !== undefined) {
            Object.defineProperty(this, 'warning', {
                value: options.warning,
                enumerable: true,
            })
        }
    }
}

// The bindings (and the document encoder) format errors as `CODE: message`
// with an optional ` (at path)`; a strict mode error made from a warning
// starts with `CODE[WARNING]`.
const enginePattern =
    /^([A-Z_]+)(?:\[([A-Z_]+)\])?: ([\s\S]*?)(?: \(at ([^()]+)\))?$/

/**
 * Turns an error thrown by a binding into a {@link RentnerPdfError}; other
 * errors are returned unchanged. `locate` adds the JSX source of the node at
 * the error's path.
 */
export function toRentnerPdfError(
    error: unknown,
    locate?: SourceLocator,
): unknown {
    if (!(error instanceof Error)) return error
    const match = enginePattern.exec(error.message)
    const [, code = '', warning, message = '', path] = match ?? []
    if (!isCode(code)) return error
    const source = path === undefined ? undefined : locate?.(path)
    return new RentnerPdfError(code, message, path, {
        cause: error,
        ...(source === undefined ? {} : { source }),
        ...(warning !== undefined && isWarningCode(warning) ? { warning } : {}),
    })
}
