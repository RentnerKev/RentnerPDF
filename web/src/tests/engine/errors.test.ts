import { describe, expect, test } from 'bun:test'
import {
    engineError,
    readEngineError,
    RentnerPdfError,
    toRentnerPdfError,
    withEngineErrorData,
} from '../../engine/errors.ts'
import { fromWorkerError, toWorkerError } from '../../worker/protocol.ts'

/** An error shaped like the bindings' errors, with raw engine data. */
function bindingError(data: unknown): Error {
    return Object.assign(new Error('engine text'), { rentnerpdf: data })
}

/** An error with `issues` in its details. */
function errorWith(code: 'INVOICE_INVALID' | 'INTERNAL', issues: string) {
    return new RentnerPdfError(code, 'original', undefined, {
        details: { issues },
    })
}

describe('toRentnerPdfError', () => {
    test('reads code, message and path from the engine error data', () => {
        const cause = bindingError({
            code: 'LIMIT_EXCEEDED',
            message: 'nodes are nested deeper than 2 levels',
            path: 'pages[0].children[0]',
        })
        const error = toRentnerPdfError(cause)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'LIMIT_EXCEEDED',
            path: 'pages[0].children[0]',
            message:
                'nodes are nested deeper than 2 levels (at pages[0].children[0])',
            cause,
        })
    })

    test('keeps multi-line messages without a path', () => {
        const error = toRentnerPdfError(
            bindingError({
                code: 'INVALID_DOCUMENT',
                message: 'expected value\nat line 1 column 2',
            }),
        )
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: undefined,
            message: 'expected value\nat line 1 column 2',
        })
    })

    test('reads the warning code of strict mode errors from the details', () => {
        const error = toRentnerPdfError(
            bindingError({
                code: 'UNSUPPORTED_CLASS',
                message: '`pading-4` is not a class',
                path: 'pages[0].children[0]',
                details: { warning: 'UNKNOWN_CLASS' },
            }),
        )
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_CLASS',
            warning: 'UNKNOWN_CLASS',
            path: 'pages[0].children[0]',
            message: '`pading-4` is not a class (at pages[0].children[0])',
        })
        // Errors not made from a warning have none.
        const plain = toRentnerPdfError(engineError('INTERNAL', 'boom'))
        expect(Object.keys(plain as object)).not.toContain('warning')
        // A warning code the package does not know is left out.
        const unknown = toRentnerPdfError(
            bindingError({
                code: 'INVALID_DOCUMENT',
                message: 'x',
                details: { warning: 'NEW_WARNING' },
            }),
        )
        expect(unknown).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: 'x',
        })
        expect(Object.keys(unknown as object)).not.toContain('warning')
    })

    test('returns errors without valid engine data unchanged', () => {
        const cases = [
            new Error('NOT_OURS: something else'),
            // The message is never parsed.
            new Error('INTERNAL: looks like an engine error (at pages[0])'),
            bindingError({ code: 'NOT_A_CODE', message: 'x' }),
            bindingError({ code: 'INTERNAL' }),
            bindingError({ code: 'INTERNAL', message: 'x', path: 3 }),
            bindingError('INTERNAL'),
        ]
        for (const unrelated of cases) {
            expect(toRentnerPdfError(unrelated)).toBe(unrelated)
        }
        expect(toRentnerPdfError('text')).toBe('text')
    })

    test('adds the JSX source of the path', () => {
        const source = {
            fileName: 'invoice.tsx',
            lineNumber: 12,
            columnNumber: 9,
        }
        const paths: string[] = []
        const error = toRentnerPdfError(
            engineError('FONT_NOT_FOUND', 'no font', 'pages[0].children[1]'),
            (path) => {
                paths.push(path)
                return source
            },
        )
        expect(paths).toEqual(['pages[0].children[1]'])
        expect(error).toMatchObject({
            code: 'FONT_NOT_FOUND',
            path: 'pages[0].children[1]',
            source,
            message: 'no font (at pages[0].children[1], invoice.tsx:12:9)',
        })
    })
})

describe('engine error data', () => {
    test('engineError writes the engine text and its data', () => {
        const cause = new Error('cause')
        const error = engineError(
            'INVALID_DOCUMENT',
            'bad src',
            'pages[0].children[0].src',
            { cause },
        )
        expect(error.message).toBe(
            'INVALID_DOCUMENT: bad src (at pages[0].children[0].src)',
        )
        expect(error.cause).toBe(cause)
        expect(readEngineError(error)).toEqual({
            code: 'INVALID_DOCUMENT',
            message: 'bad src',
            path: 'pages[0].children[0].src',
        })
        expect(engineError('INTERNAL', 'boom').message).toBe('INTERNAL: boom')
    })

    test('has the mistakes of an invoice, and no others', () => {
        const issue = { rule: 'BR-2', path: 'number', message: 'Missing' }
        const list = JSON.stringify([issue])
        expect(errorWith('INVOICE_INVALID', list).issues).toEqual([issue])
        for (const error of [
            errorWith('INTERNAL', 'plain text'),
            errorWith('INTERNAL', list),
            errorWith('INVOICE_INVALID', 'plain text'),
            errorWith('INVOICE_INVALID', '{}'),
        ]) {
            expect(error.message).toBe('original')
            expect(error.details?.issues).toBeString()
            expect(error.issues).toBeUndefined()
        }
    })

    test('keeps only string details', () => {
        expect(
            readEngineError(
                bindingError({
                    code: 'INVALID_DOCUMENT',
                    message: 'x',
                    details: { warning: 'UNKNOWN_ROLE', count: 3 },
                }),
            ),
        ).toEqual({
            code: 'INVALID_DOCUMENT',
            message: 'x',
            details: { warning: 'UNKNOWN_ROLE' },
        })
    })

    test('crosses the render worker boundary with the error', () => {
        const thrown = withEngineErrorData(new Error('engine text'), {
            code: 'UNSUPPORTED_CLASS',
            message: 'unknown class',
            path: 'pages[0].children[0].className',
            details: { warning: 'UNKNOWN_CLASS' },
        })
        // The report is structured-cloned to the page.
        const reported = structuredClone(toWorkerError(thrown))
        const rebuilt = fromWorkerError(reported)
        expect(rebuilt.message).toBe('engine text')
        expect(toRentnerPdfError(rebuilt)).toMatchObject({
            code: 'UNSUPPORTED_CLASS',
            path: 'pages[0].children[0].className',
            warning: 'UNKNOWN_CLASS',
        })
        // Other errors cross without engine data.
        const plain = fromWorkerError(
            structuredClone(toWorkerError(new Error('INTERNAL: x'))),
        )
        expect(toRentnerPdfError(plain)).toBe(plain)
    })
})

describe('RentnerPdfError', () => {
    test('formats path and source locations', () => {
        const source = { fileName: 'a.tsx', lineNumber: 3 }
        expect(
            new RentnerPdfError('INVALID_DOCUMENT', 'bad', undefined, {
                source,
            }),
        ).toMatchObject({ message: 'bad (at a.tsx:3)', source })
        const plain = new RentnerPdfError('INTERNAL', 'boom')
        expect(plain.message).toBe('boom')
        expect(Object.keys(plain)).not.toContain('source')
    })
})
