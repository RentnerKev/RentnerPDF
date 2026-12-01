import { describe, expect, test } from 'bun:test'
import { encodeDocument } from '../../engine/encode.ts'
import {
    cell,
    type DocumentInput,
    document,
    image,
    IR_VERSION,
    page,
    row,
    table,
    text,
    view,
} from '../../index.ts'

const decode = (bytes: Uint8Array): unknown =>
    JSON.parse(new TextDecoder().decode(bytes))

describe('encodeDocument', () => {
    test('writes documents without images as plain JSON', () => {
        const input = document({ title: 'T' }, [
            page({}, [view({ className: 'p-4' }, [text('Hi')])]),
        ])
        const { ir, assets } = encodeDocument(input)
        expect(new TextDecoder().decode(ir)).toBe(JSON.stringify(input))
        expect(assets).toEqual([])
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

    test('rejects image sources that are not bytes, with the path', () => {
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
            'INVALID_DOCUMENT: image src must be the image bytes (Uint8Array or ArrayBuffer); read files or fetch URLs before rendering (at pages[0].children[1].children[0].src)',
        )
    })
})
