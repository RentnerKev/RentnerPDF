/** Stable error codes shared with the Rust engine (`rentnerpdf::ErrorCode`). */
export type RentnerPdfErrorCode =
    | 'INVALID_DOCUMENT'
    | 'FONT_NOT_FOUND'
    | 'UNSUPPORTED_FONT'
    | 'UNSUPPORTED_CLASS'
    | 'LIMIT_EXCEEDED'
    | 'INTERNAL'

const codes: ReadonlySet<string> = new Set<RentnerPdfErrorCode>([
    'INVALID_DOCUMENT',
    'FONT_NOT_FOUND',
    'UNSUPPORTED_FONT',
    'UNSUPPORTED_CLASS',
    'LIMIT_EXCEEDED',
    'INTERNAL',
])

const isCode = (value: string): value is RentnerPdfErrorCode => codes.has(value)

export class RentnerPdfError extends Error {
    override readonly name = 'RentnerPdfError'

    constructor(
        readonly code: RentnerPdfErrorCode,
        message: string,
        /** IR path of the offending node, for example `pages[0].children[2]`. */
        readonly path?: string,
        options?: ErrorOptions,
    ) {
        super(path === undefined ? message : `${message} (at ${path})`, options)
    }
}

// The bindings format errors as `CODE: message` with an optional ` (at path)`.
const enginePattern = /^([A-Z_]+): ([\s\S]*?)(?: \(at ([^()]+)\))?$/

/**
 * Turns an error thrown by a binding into a {@link RentnerPdfError}; other
 * errors are returned unchanged.
 */
export function toRentnerPdfError(error: unknown): unknown {
    if (!(error instanceof Error)) return error
    const match = enginePattern.exec(error.message)
    const [, code = '', message = '', path] = match ?? []
    if (!isCode(code)) return error
    return new RentnerPdfError(code, message, path, { cause: error })
}
