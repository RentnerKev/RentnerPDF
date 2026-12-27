// What `<PdfPreview render="/api/…">` does: a request to a route that
// answers with `previewResponse()`.
import type { PreviewRenderOptions } from './Types/session.types.ts'

/** Posts `input` as JSON; the request ends with `signal`. */
export function postPreview(
    url: string,
    input: unknown,
    { request, signal }: PreviewRenderOptions,
): Promise<Response> {
    return fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: previewBody(input, request),
        signal,
    })
}

function previewBody(input: unknown, request: string): string {
    try {
        if (input === undefined) throw new TypeError('it is undefined')
        return JSON.stringify({ input, request }, carried)
    } catch (error) {
        const reason = error instanceof Error ? error.message : String(error)
        throw new TypeError(
            `<PdfPreview> cannot send input as JSON, pass a function as render to send it in your own way: ${reason}`,
            { cause: error },
        )
    }
}

/**
 * Keeps a value that JSON has, or that turns itself into one with `toJSON()`,
 * as dates do. `JSON.stringify()` alone changes the others without a word:
 * bytes and maps become objects, and `NaN` becomes `null`.
 */
function carried(
    this: Readonly<Record<string, unknown>>,
    key: string,
    value: unknown,
): unknown {
    // An object leaves out such a field, but a list would get a `null`.
    if (value === undefined && Array.isArray(this))
        throw new TypeError(`"${key}" is undefined`)
    const original = this[key]
    // A `Buffer` has a `toJSON()`, which lists its bytes.
    const type = ArrayBuffer.isView(original)
        ? tagOf(original)
        : unknownToJson(value)
    if (type === undefined) return value
    throw new TypeError(`"${key}" is ${type}`)
}

/** The kind of a value that JSON does not have; `undefined` for the others. */
function unknownToJson(value: unknown): string | undefined {
    if (typeof value === 'number')
        return Number.isFinite(value) ? undefined : String(value)
    if (typeof value === 'object' && value !== null) {
        const tag = tagOf(value)
        return tag === 'Object' || tag === 'Array' ? undefined : tag
    }
    return ['bigint', 'function', 'symbol'].includes(typeof value)
        ? typeof value
        : undefined
}

/** `Map`, `Blob` or `Uint8Array`, also for those of another window. */
function tagOf(value: object): string {
    return Object.prototype.toString.call(value).slice(8, -1)
}
