import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    type DocumentInput,
    RentnerPdfError,
} from '../../index.ts'

const font = new Uint8Array(
    readFileSync(
        new URL(
            '../../../../fixtures/fonts/NotoSans-Regular.ttf',
            import.meta.url,
        ),
    ),
)

const withClasses = (pageClass: string, textClass?: string): DocumentInput => ({
    pages: [
        {
            className: pageClass,
            children: [
                {
                    t: 'text',
                    text: 'Hello',
                    ...(textClass === undefined
                        ? {}
                        : { className: textClass }),
                },
            ],
        },
    ],
})

describe('renderDetailed', () => {
    test('returns the PDF, the page count and no warnings for valid classes', async () => {
        const engine = await createEngine({ fonts: [font] })
        const document = withClasses('p-page bg-paper text-ink', 'text-sm')
        const result = await engine.renderDetailed(document)
        expect(result.pageCount).toBe(1)
        expect(result.warnings).toEqual([])
        expect(Buffer.compare(result.pdf, await engine.render(document))).toBe(
            0,
        )
    })

    test('reports class problems with code, path, class and suggestion', async () => {
        const engine = await createEngine({ fonts: [font] })
        const result = await engine.renderDetailed(
            withClasses('p-4 hover:p-8', 'pading-4 cursor-pointer'),
        )
        expect(result.warnings).toEqual([
            {
                code: 'IGNORED_VARIANT',
                message: expect.stringContaining('`hover:`'),
                path: 'pages[0]',
                class: 'hover:p-8',
            },
            {
                code: 'UNKNOWN_CLASS',
                message: 'unknown class',
                path: 'pages[0].children[0]',
                class: 'pading-4',
                suggestion: 'p-4',
            },
            {
                code: 'NO_EFFECT',
                message: 'has no effect on paper',
                path: 'pages[0].children[0]',
                class: 'cursor-pointer',
            },
        ])
    })

    test('reports invalid typed style values at the property', async () => {
        const engine = await createEngine({ fonts: [font] })
        const result = await engine.renderDetailed({
            pages: [{ style: { color: 'nope', paddingTop: '5mm' } }],
        })
        expect(result.warnings).toEqual([
            {
                code: 'INVALID_VALUE',
                message: '`nope` is not a supported color',
                path: 'pages[0].style.color',
            },
        ])
    })
})

describe('strict', () => {
    test('turns unknown classes into UNSUPPORTED_CLASS errors', async () => {
        const engine = await createEngine({ fonts: [font], strict: true })
        const document = withClasses('p-4', 'pading-4')
        const error = await engine
            .renderDetailed(document)
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_CLASS',
            path: 'pages[0].children[0]',
        })
        expect(() => engine.renderSync(document)).toThrow(RentnerPdfError)
        expect(
            await engine.render(document).catch((caught: unknown) => caught),
        ).toMatchObject({ code: 'UNSUPPORTED_CLASS' })
    })

    test('keeps ignored variants and classes without effect as warnings', async () => {
        const engine = await createEngine({ fonts: [font], strict: true })
        const result = await engine.renderDetailed(
            withClasses('p-4 dark:bg-black', 'select-none'),
        )
        expect(result.warnings.map((warning) => warning.code)).toEqual([
            'IGNORED_VARIANT',
            'NO_EFFECT',
        ])
    })

    test('is off by default', async () => {
        const engine = await createEngine({ fonts: [font] })
        const result = await engine.renderDetailed(withClasses('pading-4'))
        expect(result.warnings.map((warning) => warning.code)).toEqual([
            'UNKNOWN_CLASS',
        ])
    })
})
