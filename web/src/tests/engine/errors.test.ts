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

    test('adds the JSX source of the path', () => {
        const source = {
            fileName: 'invoice.tsx',
            lineNumber: 12,
            columnNumber: 9,
        }
        const paths: string[] = []
        const error = toRentnerPdfError(
            new Error('FONT_NOT_FOUND: no font (at pages[0].children[1])'),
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
