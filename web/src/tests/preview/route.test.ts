// What `<PdfPreview render="/api/…">` sends to its route, and the inputs
// that JSON cannot carry.
import { afterEach, describe, expect, spyOn, test } from 'bun:test'
import { runInNewContext } from 'node:vm'
import { postPreview } from '../../preview/route.ts'
import { settle } from '../settle.ts'

const answer = new Response('RPDL')
const fetched = spyOn(globalThis, 'fetch').mockImplementation(
    Object.assign(() => Promise.resolve(answer), {
        preconnect: fetch.preconnect,
    }),
)
afterEach(() => void fetched.mockClear())

function send(input: unknown, signal = new AbortController().signal) {
    return postPreview('/api/preview', input, { request: 'AgAA', signal })
}

async function sent(input: unknown): Promise<unknown> {
    await send(input)
    const [, init] = fetched.mock.calls[0]!
    const body = JSON.parse(init?.body as string) as { input: unknown }
    return body.input
}

test('posts the input and what the preview asks for as JSON', async () => {
    const { signal } = new AbortController()
    expect(await send({ number: 'RE-1001' }, signal)).toBe(answer)
    expect(fetched.mock.calls).toEqual([
        [
            '/api/preview',
            {
                method: 'POST',
                headers: { 'content-type': 'application/json' },
                body: '{"input":{"number":"RE-1001"},"request":"AgAA"}',
                signal,
            },
        ],
    ])
    expect(fetched.mock.calls[0]![1]?.signal).toBe(signal)
})

test.each([
    ['null', null, null],
    ['text', 'A "quote" 🧾', 'A "quote" 🧾'],
    ['lists', [1, [true, null]], [1, [true, null]]],
    ['missing fields', { a: 1, b: undefined }, { a: 1 }],
    ['dates', { due: new Date(0) }, { due: '1970-01-01T00:00:00.000Z' }],
    ['toJSON()', { total: { toJSON: () => '12.50' } }, { total: '12.50' }],
    ['objects without a prototype', Object.create(null), {}],
    [
        'the fields of a class',
        new (class {
            number = 1
        })(),
        { number: 1 },
    ],
    [
        'objects of another window',
        runInNewContext('({ list: [{ a: 1 }] })'),
        { list: [{ a: 1 }] },
    ],
])('carries %s', async (_name, input, expected) => {
    expect(await sent(input)).toEqual(expected)
})

describe('an input that JSON cannot carry', () => {
    const cycle: Record<string, unknown> = {}
    cycle.self = cycle
    test.each([
        ['it is undefined', undefined],
        ['"1" is undefined', { items: ['a', undefined] }],
        ['"logo" is Uint8Array', { logo: new Uint8Array(3) }],
        ['"logo" is Uint8Array', { logo: Buffer.from('abc') }],
        ['"logo" is ArrayBuffer', { logo: new ArrayBuffer(3) }],
        ['"1" is Blob', [1, new Blob(['abc'])]],
        ['"items" is Map', { items: new Map([[1, 2]]) }],
        ['"items" is Set', { items: new Set([1]) }],
        ['"input" is Uint8Array', new Uint8Array(3)],
        ['"quantity" is NaN', { items: [{ quantity: Number.NaN }] }],
        ['"total" is Infinity', { total: Number.POSITIVE_INFINITY }],
        ['"total" is bigint', { total: 1n }],
        ['"save" is function', { save: () => undefined }],
        ['"kind" is symbol', { kind: Symbol('kind') }],
        ['cyclic', { cycle }],
    ])('fails: %s', async (reason, input) => {
        const error = await settle(Promise.resolve().then(() => send(input)))
        expect(error).toBeInstanceOf(TypeError)
        const { message } = error as TypeError
        expect(message).toStartWith(
            '<PdfPreview> cannot send input as JSON, pass a function as render to send it in your own way: ',
        )
        expect(message).toContain(reason)
        expect(fetched).not.toHaveBeenCalled()
    })
})
