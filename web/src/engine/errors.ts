import type { InvoiceIssue } from '../invoice/Types/invoice.types.ts'
import { formatSource } from '../jsx/source.ts'
import type { SourceLocation } from '../jsx/Types/element.types.ts'
import { isWarningCode } from './render-result.ts'
import type {
    EngineErrorData,
    RentnerPdfErrorCode,
    RentnerPdfErrorOptions,
    SourceLocator,
} from './Types/errors.types.ts'
import type { RentnerPdfWarningCode } from './Types/render-result.types.ts'

const codes: ReadonlySet<string> = /* @__PURE__ */ new Set<RentnerPdfErrorCode>(
    [
        'INVALID_DOCUMENT',
        'FONT_NOT_FOUND',
        'UNSUPPORTED_FONT',
        'UNSUPPORTED_IMAGE',
        'UNSUPPORTED_CLASS',
        'LIMIT_EXCEEDED',
        'INCOMPLETE_RENDER',
        'ABORTED',
        'STANDARD_VIOLATION',
        'UNSUPPORTED_LETTERHEAD',
        'INVALID_PAGE_SELECTION',
        'UNSUPPORTED_PDF',
        'INVOICE_INVALID',
        'INTERNAL',
        'ENGINE_CLOSED',
    ],
)

function isCode(value: string): value is RentnerPdfErrorCode {
    return codes.has(value)
}

/** The message of a thrown value: an `Error`'s message, else the value as text. */
export function errorMessage(error: unknown): string {
    return error instanceof Error ? error.message : String(error)
}

/** Where a problem is: its IR path and its JSX source, as far as known. */
export function location(
    path: string | undefined,
    source: SourceLocation | undefined,
): string | undefined {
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
    /** Code-specific facts, such as the rule of an invalid e-invoice. */
    declare readonly details?: Readonly<Record<string, string>>
    /**
     * Every mistake in an invoice, each with its `rule`, `path` and `message`:
     * those of `createInvoice()`, `invoiceToXml()` and `eInvoice`.
     */
    declare readonly issues?: readonly InvoiceIssue[]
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
        const text = at === undefined ? message : `${message} (at ${at})`
        super(options?.more ? `${text}\n${options.more}` : text, options)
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
        if (options?.details !== undefined) {
            this.details = Object.freeze({ ...options.details })
            // Not enumerable: a log of the error has them in its details.
            if (code === 'INVOICE_INVALID')
                Object.defineProperty(this, 'issues', {
                    value: readIssues(options.details.issues),
                })
        }
    }
}

/** The mistakes in `details.issues`; `undefined` for any other text. */
function readIssues(json = ''): readonly InvoiceIssue[] | undefined {
    try {
        const issues: unknown = JSON.parse(json)
        return Array.isArray(issues) ? issues : undefined
    } catch {
        return undefined
    }
}

/** The property of a thrown `Error` that holds its {@link EngineErrorData}. */
const DATA = 'rentnerpdf'

/**
 * The engine error data of `error` as it is, for transports that pass it on;
 * {@link readEngineError} checks it.
 */
export function uncheckedEngineErrorData(error: object): unknown {
    return Reflect.get(error, DATA)
}

/** `error` carrying the engine error `data`, like the bindings' errors. */
export function withEngineErrorData<E extends Error>(
    error: E,
    data: EngineErrorData,
): E {
    return Object.assign(error, { [DATA]: data })
}

/**
 * An engine error raised by the TypeScript layer, shaped like the bindings'
 * errors (message `CODE: message (at path)`), so `toRentnerPdfError` adds
 * the JSX source of its path.
 */
export function engineError(
    code: RentnerPdfErrorCode,
    message: string,
    path?: string,
    options?: ErrorOptions,
): Error {
    const at = path === undefined ? '' : ` (at ${path})`
    return withEngineErrorData(
        new Error(`${code}: ${message}${at}`, options),
        path === undefined ? { code, message } : { code, message, path },
    )
}

function readDetails(
    value: unknown,
): Readonly<Record<string, string>> | undefined {
    if (typeof value !== 'object' || value === null) return undefined
    const details: Record<string, string> = {}
    for (const [name, detail] of Object.entries(value)) {
        if (typeof detail === 'string') details[name] = detail
    }
    return details
}

/**
 * The engine error data of a thrown value or of a render worker's report;
 * `undefined` for other values. The data may come from a binding or from
 * another realm, so every field is checked.
 */
export function readEngineError(value: unknown): EngineErrorData | undefined {
    if (typeof value !== 'object' || value === null) return undefined
    const data = uncheckedEngineErrorData(value)
    if (typeof data !== 'object' || data === null) return undefined
    const code: unknown = Reflect.get(data, 'code')
    const message: unknown = Reflect.get(data, 'message')
    const path: unknown = Reflect.get(data, 'path')
    if (
        typeof code !== 'string' ||
        !isCode(code) ||
        typeof message !== 'string' ||
        (path !== undefined && typeof path !== 'string')
    ) {
        return undefined
    }
    const details = readDetails(Reflect.get(data, 'details'))
    return {
        code,
        message,
        ...(path === undefined ? {} : { path }),
        details,
    }
}

/**
 * Turns an engine error (see {@link readEngineError}) into a
 * {@link RentnerPdfError}; other errors are returned unchanged. `locate`
 * adds the JSX source of the node at the error's path.
 */
export function toRentnerPdfError(
    error: unknown,
    locate?: SourceLocator,
): unknown {
    const data = readEngineError(error)
    if (data === undefined) return error
    const { code, message, path, details } = data
    const source = path === undefined ? undefined : locate?.(path)
    const warning = details?.warning
    return new RentnerPdfError(code, message, path, {
        cause: error,
        ...(source === undefined ? {} : { source }),
        ...(details === undefined ? {} : { details }),
        ...(warning !== undefined && isWarningCode(warning) ? { warning } : {}),
    })
}

/**
 * Sets the `componentStack` property of a thrown object; frozen errors keep
 * their original properties.
 */
export function defineComponentStack(error: object, stack: string): void {
    try {
        Object.defineProperty(error, 'componentStack', {
            value: stack,
            writable: true,
            enumerable: true,
            configurable: true,
        })
    } catch {
        // Frozen errors keep their original properties.
    }
}
