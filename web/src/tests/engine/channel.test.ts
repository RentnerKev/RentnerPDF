import { describe, expect, test } from 'bun:test'
import { ColumnarChannel } from '../../engine/channel.ts'
import { encodeDocument } from '../../engine/encode.ts'
import { RentnerPdfError, toRentnerPdfError } from '../../engine/errors.ts'
import {
    document,
    image,
    IR_VERSION,
    type NodeInput,
    page,
    table,
    type TableColumn,
    text,
} from '../../index.ts'

const decode = (bytes: Uint8Array): unknown =>
    JSON.parse(new TextDecoder().decode(bytes))

const u32 = (bytes: Uint8Array | undefined): number[] => {
    if (bytes === undefined) return []
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    return Array.from({ length: bytes.byteLength / 4 }, (_, index) =>
        view.getUint32(index * 4, true),
    )
}

const f64 = (bytes: Uint8Array | undefined): number[] => {
    if (bytes === undefined) return []
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    return Array.from({ length: bytes.byteLength / 8 }, (_, index) =>
        view.getFloat64(index * 8, true),
    )
}

interface Item {
    readonly name: string
    readonly qty: number
    readonly cents: number | null
}

const items: Item[] = [
    { name: 'Kaffee', qty: 2, cents: 1250 },
    { name: 'Grüße 😀', qty: 1, cents: null },
    { name: '', qty: 10, cents: -5 },
]

const columns = [
    { key: 'name', header: 'Artikel', width: '1fr' },
    { key: 'qty', header: 'Menge', align: 'right' },
    {
        key: 'cents',
        header: 'Betrag',
        sum: true,
        format: { minorUnits: 2, decimal: ',' },
    },
] satisfies TableColumn<Item>[]

/** The message of the error `run` throws. */
const message = (run: () => void): string => {
    try {
        run()
    } catch (error) {
        return (error as Error).message
    }
    throw new Error('expected an error')
}

/** Encodes a page with `nodes`; throws the encoder's error. */
const encodePage = (...nodes: NodeInput[]) =>
    encodeDocument(document({}, [page({}, nodes)]))

describe('the columnar channel', () => {
    test('transfers exactly the ASCII bytes and used typed array cells', () => {
        const channel = new ColumnarChannel()
        const rows = [
            { name: 'invoice \n', cents: 100 },
            { name: '\u0000\tUSD', cents: null },
        ]
        for (let index = 0; index < 3; index++) {
            channel.text(rows, 'name', 'table')
            channel.values(rows, 'cents', 'table')
        }
        const assets: Uint8Array<ArrayBuffer>[] = []
        channel.finish((asset) => assets.push(asset) - 1)
        const clone = structuredClone(assets, {
            transfer: assets.map(({ buffer }) => buffer),
        })
        expect(assets.map(({ byteLength }) => byteLength)).toEqual([0, 0, 0])
        expect(clone.map(({ byteLength }) => byteLength)).toEqual([42, 24, 48])
        expect(
            clone.every(
                ({ buffer, byteLength }) => buffer.byteLength === byteLength,
            ),
        ).toBe(true)
        expect(new TextDecoder().decode(clone[0])).toBe(
            'invoice \n\u0000\tUSD'.repeat(3),
        )
        expect(u32(clone[1])).toEqual([9, 14, 23, 28, 37, 42])
        expect(f64(clone[2])).toEqual([
            100,
            Number.NaN,
            100,
            Number.NaN,
            100,
            Number.NaN,
        ])
    })

    test('mixed UTF-8 keeps exactly the bytes it can transfer', () => {
        const label = `${'a'.repeat(10_000)} €äü`
        const { assets } = encodePage(
            table({ data: [{ name: label, qty: 1, cents: 100 }], columns }),
        )
        const [textBytes, ends, values] = assets
        expect(new TextDecoder().decode(textBytes)).toBe(`${label}1`)
        expect(u32(ends)).toEqual([label.length, label.length + 1])
        expect(f64(values)).toEqual([100])
        for (const asset of assets) {
            expect(asset.byteOffset).toBe(0)
            expect(asset.buffer.byteLength).toBe(asset.byteLength)
        }
    })

    test('moves data table cells into three buffers next to the JSON', () => {
        const { ir, assets } = encodePage(
            table({ data: items, columns, rowClassName: 'odd:bg-gray-50' }),
        )
        expect(decode(ir)).toEqual({
            v: IR_VERSION,
            pages: [
                {
                    children: [
                        {
                            t: 'table',
                            rows: 3,
                            rowClassName: 'odd:bg-gray-50',
                            columns: [
                                {
                                    key: 'name',
                                    header: 'Artikel',
                                    width: '1fr',
                                    text: { at: 0, len: 3 },
                                },
                                {
                                    key: 'qty',
                                    header: 'Menge',
                                    align: 'right',
                                    text: { at: 3, len: 3 },
                                },
                                {
                                    key: 'cents',
                                    header: 'Betrag',
                                    sum: true,
                                    format: { minorUnits: 2, decimal: ',' },
                                    values: { at: 0, len: 3 },
                                },
                            ],
                        },
                    ],
                },
            ],
            channel: { text: 0, ends: 1, values: 2 },
        })
        const [textBytes, ends, values] = assets
        expect(new TextDecoder().decode(textBytes)).toBe('KaffeeGrüße 😀2110')
        // UTF-16 end offsets: the emoji counts two code units.
        expect(u32(ends)).toEqual([6, 14, 14, 15, 16, 18])
        expect(f64(values)).toEqual([1250, Number.NaN, -5])
    })

    test('shares one channel between tables, with consecutive ranges', () => {
        const small = [{ name: 'a', qty: 1, cents: 1 }]
        const { ir, assets } = encodePage(
            table({ data: small, columns }),
            text('between'),
            table({ data: items, columns }),
            image({ src: new Uint8Array([1]) }),
        )
        const wire = decode(ir) as {
            pages: { children: { columns?: unknown[]; asset?: number }[] }[]
            channel: unknown
        }
        const [first, , second, picture] = wire.pages[0]?.children ?? []
        expect(first?.columns?.[2]).toMatchObject({ values: { at: 0, len: 1 } })
        expect(second?.columns?.[0]).toMatchObject({ text: { at: 2, len: 3 } })
        expect(second?.columns?.[2]).toMatchObject({
            values: { at: 1, len: 3 },
        })
        // Image assets come first; the channel's buffers follow.
        expect(picture?.asset).toBe(0)
        expect(wire.channel).toEqual({ text: 1, ends: 2, values: 3 })
        expect(assets).toHaveLength(4)
    })

    test('documents without data tables have no channel', () => {
        const { ir, assets } = encodePage(text('x'))
        expect(decode(ir)).not.toHaveProperty('channel')
        expect(assets).toEqual([])
    })

    test('an empty data table still references the channel', () => {
        const { ir, assets } = encodePage(
            table({ data: [] as Item[], columns }),
        )
        expect(decode(ir)).toMatchObject({
            channel: { text: 0, ends: 1, values: 2 },
        })
        expect(assets.map((buffer) => buffer.byteLength)).toEqual([0, 0, 0])
    })

    test('repairs lone surrogates so cells never merge across a boundary', () => {
        const channel = new ColumnarChannel()
        const rows = [
            { s: 'a\uD83D' },
            { s: '' },
            { s: '\uDE00b' },
            { s: 'o\uD800k😀' },
        ]
        channel.text(rows, 's', 'pages[0].children[0]')
        const buffers: Uint8Array[] = []
        channel.finish((buffer) => buffers.push(buffer) - 1)
        expect(new TextDecoder().decode(buffers[0])).toBe('a��bo�k😀')
        expect(u32(buffers[1])).toEqual([2, 2, 4, 9])
    })

    test('reads each row property once and retains completed columns after an error', () => {
        const channel = new ColumnarChannel()
        let textReads = 0
        let valueReads = 0
        const rows = [
            {
                get label() {
                    textReads++
                    return 'ascii😀'
                },
                get amount() {
                    valueReads++
                    return -0
                },
            },
        ]
        channel.text(rows, 'label', 'table')
        channel.values(rows, 'amount', 'table')
        expect(() =>
            channel.text(
                [{ label: 'discard' }, { label: false }],
                'label',
                'table',
            ),
        ).toThrow('table.data[1].label')
        expect(channel.text([{ label: 'é' }], 'label', 'table')).toEqual({
            at: 1,
            len: 1,
        })
        const buffers: Uint8Array[] = []
        channel.finish((buffer) => buffers.push(buffer) - 1)
        expect([textReads, valueReads]).toEqual([1, 1])
        expect(new TextDecoder().decode(buffers[0])).toBe('ascii😀é')
        expect(u32(buffers[1])).toEqual([7, 8])
        expect(f64(buffers[2])).toEqual([-0])
    })

    test('writes numbers and bigints as text, empty values as empty cells', () => {
        const channel = new ColumnarChannel()
        const rows = [{ v: 1.5 }, { v: 12n }, { v: null }, {}]
        channel.text(rows, 'v', 'p')
        const buffers: Uint8Array[] = []
        channel.finish((buffer) => buffers.push(buffer) - 1)
        expect(new TextDecoder().decode(buffers[0])).toBe('1.512')
        expect(u32(buffers[1])).toEqual([3, 5, 5, 5])
    })

    test('accepts safe bigints as minor units', () => {
        const channel = new ColumnarChannel()
        channel.values([{ v: 9_007_199_254_740_991n }, { v: -3n }], 'v', 'p')
        const buffers: Uint8Array[] = []
        channel.finish((buffer) => buffers.push(buffer) - 1)
        expect(f64(buffers[2])).toEqual([9_007_199_254_740_991, -3])
    })

    test('rejects cells it cannot write, with the row and key', () => {
        const at = 'pages[0].children[0]'
        expect(
            message(() =>
                encodePage(
                    table({
                        data: [{ name: 'x', qty: 1, cents: 12.5 }] as Item[],
                        columns,
                    }),
                ),
            ),
        ).toBe(
            `INVALID_DOCUMENT: column "cents" holds integers in minor units (cents) within ±Number.MAX_SAFE_INTEGER; row 0 has 12.5 (at ${at}.data[0].cents)`,
        )
        expect(
            message(() =>
                new ColumnarChannel().values(
                    [{ v: 1 }, { v: 2 ** 53 }],
                    'v',
                    at,
                ),
            ),
        ).toContain(`row 1 has 9007199254740992 (at ${at}.data[1].v)`)
        expect(
            message(() => new ColumnarChannel().values([{ v: '12' }], 'v', at)),
        ).toContain('row 0 has a string')
        expect(
            message(() =>
                new ColumnarChannel().text([{ d: new Date(0) }], 'd', at),
            ),
        ).toBe(
            `INVALID_DOCUMENT: column "d" shows strings and numbers; row 0 has a Date, format it as a string first (at ${at}.data[0].d)`,
        )
        expect(
            message(() =>
                encodeDocument({
                    pages: [
                        {
                            children: [
                                {
                                    t: 'table',
                                    data: [{}],
                                    columns: [{ header: 'x' }],
                                },
                            ],
                        },
                    ],
                }),
            ),
        ).toContain(`(at ${at}.columns[0].key)`)
        expect(
            message(() =>
                encodeDocument({
                    pages: [
                        {
                            children: [
                                {
                                    t: 'table',
                                    data: {} as unknown as object[],
                                },
                            ],
                        },
                    ],
                }),
            ),
        ).toContain(`(at ${at}.data)`)
    })

    test('rejects rows that are null or undefined, with the row', () => {
        const at = 'pages[0].children[0]'
        let thrown: unknown
        try {
            encodePage(
                table({
                    data: [{ name: 'a' }, null] as unknown as Item[],
                    columns,
                }),
            )
        } catch (error) {
            thrown = toRentnerPdfError(error)
        }
        expect(thrown).toBeInstanceOf(RentnerPdfError)
        expect(thrown).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: `${at}.data[1]`,
            message: `table data must be an array of row objects; row 1 is null (at ${at}.data[1])`,
        })
        // A hole in the array, in a number column.
        const rows: object[] = [{ v: 1 }]
        rows[2] = { v: 2 }
        expect(
            message(() => new ColumnarChannel().values(rows, 'v', at)),
        ).toBe(
            `INVALID_DOCUMENT: table data must be an array of row objects; row 1 is undefined (at ${at}.data[1])`,
        )
    })

    test('encodes 10,000 rows with one entry per cell', () => {
        const data = Array.from({ length: 10_000 }, (_, index) => ({
            name: `Position ${index} – Übertrag`,
            qty: index,
            cents: index * 100 - 5_000,
        }))
        const { ir, assets } = encodePage(table({ data, columns }))
        expect(ir.byteLength).toBeLessThan(1_000)
        const [, ends, values] = assets
        expect(u32(ends)).toHaveLength(20_000)
        expect(f64(values)).toHaveLength(10_000)
        expect(f64(values).at(-1)).toBe(994_900)
    })
})
