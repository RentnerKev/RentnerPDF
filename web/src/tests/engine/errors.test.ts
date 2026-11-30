import { describe, expect, test } from 'bun:test'
import { RentnerPdfError, toRentnerPdfError } from '../../engine/errors.ts'

describe('toRentnerPdfError', () => {
    test('parses code, message and path from binding errors', () => {
        const cause = new Error(
            'LIMIT_EXCEEDED: nodes are nested deeper than 2 levels (at pages[0].children[0])',
        )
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
            new Error('INVALID_DOCUMENT: expected value\nat line 1 column 2'),
        )
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: undefined,
            message: 'expected value\nat line 1 column 2',
        })
    })

    test('returns unrelated errors unchanged', () => {
        const unrelated = new Error('NOT_OURS: something else')
        expect(toRentnerPdfError(unrelated)).toBe(unrelated)
        expect(toRentnerPdfError('text')).toBe('text')
    })
})
