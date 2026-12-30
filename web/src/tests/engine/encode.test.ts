import { describe, expect, test } from 'bun:test'
import { encodeDocument } from '../../engine/encode.ts'
import {
    cell,
    createEngine,
    type DocumentInput,
    document,
    image,
    IR_VERSION,
    page,
    svg,
    row,
    table,
    text,
    view,
} from '../../index.ts'
import { settle } from '../settle.ts'

function decode(bytes: Uint8Array): unknown {
    return JSON.parse(new TextDecoder().decode(bytes))
}

describe('encodeDocument', () => {
    test('writes documents without images as plain JSON', () => {
        const input = document({ title: 'T' }, [
            page({}, [view({ className: 'p-4' }, [text('Hi')])]),
        ])
        const { ir, assets } = encodeDocument(input)
        expect(new TextDecoder().decode(ir)).toBe(JSON.stringify(input))
        expect(assets).toEqual([])
    })

    test('carries document-local hyphenation through factories and JSON', () => {
        const exceptions = ['off\u00adice', 'prototype']
        const input = document({
            hyphenation: { minWord: 6, minBefore: 2, exceptions },
        })
        exceptions.push('another')
        const hyphenation = {
            minWord: 6,
            minBefore: 2,
            exceptions: ['off\u00adice', 'prototype'],
        }
        const expected = { v: IR_VERSION, pages: [], hyphenation }
        expect(decode(encodeDocument(input).ir)).toEqual(expected)
        expect(decode(encodeDocument({ pages: [], hyphenation }).ir)).toEqual(
            expected,
        )
    })

    test('adds the IR version when it is missing', () => {
        const { ir } = encodeDocument({ pages: [] })
        expect(decode(ir)).toEqual({ v: IR_VERSION, pages: [] })
    })

    test('moves image bytes into the asset channel, once per buffer', () => {
        const logo = new Uint8Array([1, 2, 3])
        const photo = new Uint8Array([4, 5]).buffer
        const input = document({}, [
            page({}, [
                image({ src: logo, alt: 'Logo', className: 'w-32' }),
                view({}, [image({ src: photo }), text('x')]),
            ]),
            page({}, [image({ src: logo, role: 'artifact' })]),
        ])
        const { ir, assets } = encodeDocument(input)
        expect(decode(ir)).toEqual({
            v: IR_VERSION,
            pages: [
                {
                    children: [
                        {
                            t: 'image',
                            asset: 0,
                            alt: 'Logo',
                            className: 'w-32',
                        },
                        {
                            t: 'view',
                            children: [
                                { t: 'image', asset: 1 },
                                { t: 'text', text: 'x' },
                            ],
                        },
                    ],
                },
                { children: [{ t: 'image', asset: 0, role: 'artifact' }] },
            ],
        })
        expect(assets).toHaveLength(2)
        // Uint8Arrays travel as they are; an ArrayBuffer gets a view.
        expect(assets[0]).toBe(logo)
        expect([...(assets[1] ?? [])]).toEqual([4, 5])
    })

    test('finds images in table cells and names their path', () => {
        const logo = new Uint8Array([1, 2, 3])
        const plain = table({}, [row({}, [cell({}, 'x')])])
        const input = document({}, [
            page({}, [
                plain,
                table({}, [
                    row({ header: true }, [cell({}, 'Logo')]),
                    row({}, [cell({}, 'y'), cell({}, [image({ src: logo })])]),
                ]),
            ]),
        ])
        const { ir, assets } = encodeDocument(input)
        const decoded = decode(ir) as {
            pages: { children: { children: { children: unknown[] }[] }[] }[]
        }
        expect(decoded.pages[0]?.children[1]?.children[1]?.children[1]).toEqual(
            { t: 'cell', children: [{ t: 'image', asset: 0 }] },
        )
        expect(assets).toEqual([logo])
        const invalid = {
            pages: [
                {
                    children: [
                        {
                            t: 'table',
                            children: [
                                {
                                    t: 'row',
                                    children: [
                                        {
                                            t: 'cell',
                                            children: [
                                                { t: 'image', src: 'x.png' },
                                            ],
                                        },
                                    ],
                                },
                            ],
                        },
                    ],
                },
            ],
        } as unknown as DocumentInput
        expect(() => encodeDocument(invalid)).toThrow(
            '(at pages[0].children[0].children[0].children[0].children[0].src)',
        )
    })

    test('equal bytes in different buffers are separate assets', () => {
        const { assets } = encodeDocument(
            document({}, [
                page({}, [
                    image({ src: new Uint8Array([1]) }),
                    image({ src: new Uint8Array([1]) }),
                ]),
            ]),
        )
        expect(assets).toHaveLength(2)
    })

    test('leaves the input document unchanged', () => {
        const input = document({}, [
            page({}, [view({}, [image({ src: new Uint8Array([1]) })])]),
        ])
        const before = structuredClone(input)
        encodeDocument(input)
        expect(input).toEqual(before)
    })

    test('sends SVG markup as UTF-8, once per string or buffer', () => {
        const markup =
            '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>'
        const file = new TextEncoder().encode(markup)
        const { ir, assets } = encodeDocument(
            document({}, [
                page({}, [
                    svg({ src: markup, alt: 'Dot' }),
                    svg({ src: markup }),
                    svg({ src: file, className: 'w-4' }),
                ]),
            ]),
        )
        expect(decode(ir)).toMatchObject({
            pages: [
                {
                    children: [
                        { t: 'svg', asset: 0, alt: 'Dot' },
                        { t: 'svg', asset: 0 },
                        { t: 'svg', asset: 1, className: 'w-4' },
                    ],
                },
            ],
        })
        expect(assets).toEqual([file, file])
        expect(assets[1]).toBe(file)
    })

    test('rejects SVG sources that are neither markup nor bytes', () => {
        const input = {
            pages: [{ children: [{ t: 'svg', src: 42 }] }],
        } as unknown as DocumentInput
        expect(() => encodeDocument(input)).toThrow(
            "INVALID_DOCUMENT: svg src must be SVG markup, the bytes of an SVG file (Uint8Array or ArrayBuffer), a data URL with them or file('logo.svg') for a file of your project; fetch other URLs before rendering (at pages[0].children[0].src)",
        )
    })

    test('rejects image sources that are paths, with the path of the node', () => {
        const input = {
            pages: [
                {
                    children: [
                        { t: 'text', text: 'x' },
                        {
                            t: 'view',
                            children: [{ t: 'image', src: 'logo.png' }],
                        },
                    ],
                },
            ],
        } as unknown as DocumentInput
        expect(() => encodeDocument(input)).toThrow(
            "INVALID_DOCUMENT: image src must be the image bytes (Uint8Array or ArrayBuffer), a data URL with them or file('logo.png') for a file of your project; fetch other URLs before rendering (at pages[0].children[1].children[0].src)",
        )
    })

    test('encodes assets in headers, footers and variants', () => {
        const logo = new Uint8Array([1, 2, 3])
        const stationery = new Uint8Array([4, 5])
        const input = document({}, [
            page(
                {
                    header: view({}, [image({ src: logo })]),
                    footer: text('Footer'),
                    first: {
                        header: image({ src: logo }),
                        letterhead: { src: stationery },
                    },
                    last: { footer: null, letterhead: null },
                },
                [text('Body')],
            ),
        ])
        const { ir, assets } = encodeDocument(input)
        expect(decode(ir)).toEqual({
            v: IR_VERSION,
            pages: [
                {
                    header: {
                        t: 'view',
                        children: [{ t: 'image', asset: 0 }],
                    },
                    footer: { t: 'text', text: 'Footer' },
                    first: {
                        header: { t: 'image', asset: 0 },
                        letterhead: { asset: 1 },
                    },
                    last: { footer: null, letterhead: null },
                    children: [{ t: 'text', text: 'Body' }],
                },
            ],
        })
        expect(assets).toEqual([logo, stationery])
    })

    test('names the path of invalid sources in headers and variants', () => {
        const header = {
            pages: [
                {
                    header: {
                        t: 'view',
                        children: [{ t: 'image', src: 'logo.png' }],
                    },
                },
            ],
        } as unknown as DocumentInput
        expect(() => encodeDocument(header)).toThrow(
            '(at pages[0].header.children[0].src)',
        )
        const letterhead = {
            pages: [{}, { even: { letterhead: { src: 'paper.pdf' } } }],
        } as unknown as DocumentInput
        expect(() => encodeDocument(letterhead)).toThrow(
            '(at pages[1].even.letterhead.src)',
        )
    })

    test('rejects NaN and Infinity, which JSON writes as null, with the path', async () => {
        const opacity = document({}, [
            page({ first: { header: null } }, [
                view({ style: { opacity: 0 / 0 } }, [text('null')]),
            ]),
        ])
        expect(() => encodeDocument(opacity)).toThrow(
            'INVALID_DOCUMENT: expected a finite number, got NaN (at pages[0].children[0].style.opacity)',
        )
        const total = document({}, [
            page({}, [table({}, [row({}, [cell({ value: 1 / 0 }, 'Total')])])]),
        ])
        const engine = await createEngine({ backend: 'wasm' })
        try {
            expect(await settle(engine.render(total))).toMatchObject({
                code: 'INVALID_DOCUMENT',
                path: 'pages[0].children[0].children[0].children[0].value',
                message: expect.stringContaining(
                    'expected a finite number, got Infinity',
                ),
            })
        } finally {
            await engine.close()
        }
        // An explicit null of a page variant is still valid.
        const plain = document({}, [
            page({ first: { header: null } }, [text('null')]),
        ])
        expect(decode(encodeDocument(plain).ir)).toEqual(plain)
    })
})
