// What the evaluation reports about elements and their children.
import { hostName } from '../components/host.ts'
import { defineComponentStack, RentnerPdfError } from '../engine/errors.ts'
import { isElement } from './element.ts'
import { formatSource, sourceOf } from './source.ts'
import type { PdfElement, SourceLocation } from './Types/element.types.ts'
import type { Item } from './Types/evaluate.types.ts'

export function componentName(type: unknown): string {
    const name = hostName(type)
    if (name !== undefined) return name
    if (typeof type !== 'function') return 'Anonymous'
    if ('displayName' in type && typeof type.displayName === 'string') {
        return type.displayName
    }
    return type.name === '' ? 'Anonymous' : type.name
}

export function quote(value: string): string {
    return JSON.stringify(
        value.length > 40 ? `${value.slice(0, 37)}...` : value,
    )
}

/**
 * Names a value where something else is expected, for the end of a message:
 * React elements and promises come with what to do about them.
 */
export function describe(value: unknown): string {
    if (isElement(value)) return `<${componentName(value.type)}>`
    if (typeof value === 'function') return `function ${componentName(value)}`
    if (typeof value === 'string') return quote(value)
    if (typeof value === 'object' && value !== null) {
        if ('$$typeof' in value) {
            return 'a React element; set jsxImportSource to @rentnerkev/pdf, or use the components and renderToPdf() of @rentnerkev/pdf/react'
        }
        if (value instanceof Promise) return 'a promise; await it first'
        // Module namespaces have no constructor, and in data the name can be
        // a field with any value.
        const type: unknown = value.constructor
        const name: unknown = typeof type === 'function' ? type.name : ''
        return typeof name !== 'string' || name === '' || name === 'Object'
            ? `an object with keys {${Object.keys(value).join(', ')}}`
            : `an instance of ${name}`
    }
    return String(value)
}

export function describeItem(item: Item): string {
    return item.kind === 'text'
        ? `text ${quote(item.value)}`
        : `<${componentName(item.element.type)}>`
}

export function invalid(
    message: string,
    source: SourceLocation | undefined,
): RentnerPdfError {
    return new RentnerPdfError(
        'INVALID_DOCUMENT',
        message,
        undefined,
        source === undefined ? undefined : { source },
    )
}

/** Whether `error` is the `ABORTED` error of a cancelled evaluation. */
function isAborted(error: unknown): boolean {
    return error instanceof RentnerPdfError && error.code === 'ABORTED'
}

/**
 * Appends the element to the error's component stack, innermost first.
 * `ABORTED` errors stay unchanged: they can be the caller's abort reason.
 */
export function withFrame(error: unknown, element: PdfElement): unknown {
    if (typeof error !== 'object' || error === null || isAborted(error)) {
        return error
    }
    const previous =
        'componentStack' in error && typeof error.componentStack === 'string'
            ? error.componentStack
            : ''
    const name = componentName(element.type)
    const source = sourceOf(element)
    const frame =
        source === undefined
            ? `\n    in ${name}`
            : `\n    in ${name} (at ${formatSource(source)})`
    defineComponentStack(error, previous + frame)
    return error
}

export function withFrameAsync<T>(
    promise: Promise<T>,
    element: PdfElement,
): Promise<T> {
    return promise.catch((error: unknown) => {
        throw withFrame(error, element)
    })
}
