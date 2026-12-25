import { describe, expect, spyOn, test } from 'bun:test'
import { type BackendLoaders, loadBackend } from '../../engine/backend.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type { BackendChoice } from '../../engine/Types/backend.types.ts'
import { createEngine } from '../../index.ts'
import { nativeBinding } from '../../native/loader.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import { notoSans } from '../fixtures.ts'
import { labelDocument } from './batch-documents.ts'

const options = {
    fonts: [notoSans],
    defaultFonts: [],
    strict: false,
    imageCacheBytes: undefined,
}

async function createBackend(choice: BackendChoice, loaders: BackendLoaders) {
    return (await loadBackend(choice, undefined, loaders))(options)
}

function missingAddon(): never {
    throw new Error('no native binding for test-os')
}

describe('backend selection', () => {
    test('auto uses the native addon where it loads', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        expect(engine.backend).toBe('native')
    })

    test('native and wasm are selected explicitly', async () => {
        const native = await createEngine({
            fonts: [notoSans],
            backend: 'native',
        })
        const wasm = await createEngine({ fonts: [notoSans], backend: 'wasm' })
        expect(native.backend).toBe('native')
        expect(wasm.backend).toBe('wasm')
    })

    test('auto falls back to WebAssembly with a one-time hint', async () => {
        const warn = spyOn(console, 'warn').mockImplementation(() => {})
        try {
            const loaders = { native: missingAddon, wasm: loadWasmBinding }
            const first = await createBackend('auto', loaders)
            const second = await createBackend('auto', loaders)
            expect(first.name).toBe('wasm')
            expect(second.name).toBe('wasm')
            expect(warn).toHaveBeenCalledTimes(1)
            expect(String(warn.mock.calls[0]?.[0])).toContain(
                'no native binding for test-os',
            )
        } finally {
            warn.mockRestore()
        }
    })

    test('native never falls back', async () => {
        const loaders = { native: missingAddon, wasm: loadWasmBinding }
        await expect(createBackend('native', loaders)).rejects.toThrow(
            'no native binding for test-os',
        )
    })

    test('without any engine the error keeps both causes', async () => {
        const error = await createBackend('auto', {
            native: missingAddon,
            wasm: () => Promise.reject(new Error('no wasm engine')),
        }).catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(AggregateError)
        expect((error as AggregateError).message).toContain(
            'could not load its native or WebAssembly engine',
        )
        expect((error as AggregateError).errors).toHaveLength(2)
    })

    test('an engine that reads another IR version is refused', async () => {
        const wasm = await loadWasmBinding()
        const loaders = {
            native: () => ({ ...nativeBinding(), irVersion: () => 7 }),
            wasm: async () => ({ ...wasm, irVersion: () => 7 }),
        }
        for (const backend of ['native', 'wasm'] as const) {
            // eslint-disable-next-line no-await-in-loop -- one backend at a time
            await expect(createBackend(backend, loaders)).rejects.toThrow(
                'reads IR version 7, but this package writes version 1',
            )
        }
    })

    test('engine errors are reported, not a reason to fall back', async () => {
        const error = await createEngine({
            fonts: [new TextEncoder().encode('not a font')],
        }).catch((caught: unknown) => caught)
        expect(error).toMatchObject({ code: 'UNSUPPORTED_FONT' })
    })
})

test('native renders share a close token and use separate caller tokens', async () => {
    const binding = nativeBinding()
    const tokens: InstanceType<typeof binding.NativeCancelToken>[] = []
    const close = new AbortController()
    const load = await loadBackend('native', undefined, {
        native: () => ({
            ...binding,
            NativeCancelToken: new Proxy(binding.NativeCancelToken, {
                construct(target) {
                    const token = new target()
                    tokens.push(token)
                    return token
                },
            }),
        }),
        wasm: loadWasmBinding,
    })
    const backend = load(options, close.signal)
    try {
        const document = encodeDocument(labelDocument('shared close token'))
        await backend.render(document, close.signal)
        await backend.renderDetailed(document, close.signal)
        expect(tokens).toHaveLength(1)

        const caller = new AbortController()
        caller.abort()
        await expect(backend.render(document, caller.signal)).rejects.toThrow(
            'ABORTED',
        )
        expect(tokens).toHaveLength(2)
        expect(tokens.map((token) => token.cancelled)).toEqual([false, true])
        close.abort()
        expect(tokens[0]?.cancelled).toBe(true)
    } finally {
        backend.close()
    }
})

describe('both bindings', () => {
    const loaders = { native: nativeBinding, wasm: loadWasmBinding }
    const backends = ['native', 'wasm'] as const

    test('markup debug paths reach as deep as the engine renders', async () => {
        // Deeper than the default limits allow, within the engine's maxDepth.
        const depth = 70
        const views = Array.from(
            { length: depth },
            (_, index) => `<rpdf-view debug="${index + 1}">`,
        )
        const markup = new TextEncoder().encode(
            `<rpdf-document><rpdf-page debug="0">${views.join('')}${'</rpdf-view>'.repeat(depth)}</rpdf-page></rpdf-document>`,
        )
        for (const choice of backends) {
            // eslint-disable-next-line no-await-in-loop -- one backend at a time
            const backend = (await loadBackend(choice, undefined, loaders))({
                ...options,
                limits: { maxDepth: 200 },
            })
            try {
                const paths = backend.markupDebugPaths(markup)
                expect(paths).toHaveLength(depth + 1)
                expect(paths.at(-1)).toEqual({
                    path: `pages[0]${'.children[0]'.repeat(depth)}`,
                    debug: String(depth),
                })
            } finally {
                backend.close()
            }
        }
    })

    test('channel indices that are not asset indices fail alike', async () => {
        const markup = new TextEncoder().encode(
            '<rpdf-document><rpdf-page></rpdf-page></rpdf-document>',
        )
        for (const choice of backends) {
            // eslint-disable-next-line no-await-in-loop -- one backend at a time
            const backend = (await loadBackend(choice, undefined, loaders))(
                options,
            )
            try {
                for (const text of [-1, 0.5, Number.NaN, 2 ** 32]) {
                    // The native backend throws before it starts the render.
                    async function render() {
                        return backend.renderMarkup({
                            markup,
                            assets: [new Uint8Array(1)],
                            channel: { text },
                        })
                    }
                    // eslint-disable-next-line no-await-in-loop -- one case at a time
                    await expect(render()).rejects.toThrow(
                        'INVALID_DOCUMENT: channel.text must be an asset index',
                    )
                }
            } finally {
                backend.close()
            }
        }
    })
})

describe('native binding options', () => {
    test('threads and cache sizes are integers in range, not wrapped', () => {
        const binding = nativeBinding()
        for (const [values, message] of [
            [
                { threads: -1 },
                'threads must be an integer from 0 to 1024; got -1',
            ],
            [{ threads: 1.5 }, 'threads must be an integer from 0 to 1024'],
            [{ threads: 1025 }, 'threads must be an integer from 0 to 1024'],
            [
                { imageCacheBytes: 2 ** 32 },
                'imageCacheBytes must be an integer from 0 to 4294967295',
            ],
            [
                { shapedRunsMax: Number.NaN },
                'shapedRunsMax must be an integer from 0 to 4294967295; got NaN',
            ],
        ] as const) {
            expect(
                () => new binding.NativeEngine([notoSans], [], values),
            ).toThrow(`INVALID_DOCUMENT: ${message}`)
        }
        const engine = new binding.NativeEngine([notoSans], [], {
            threads: 1024,
            imageCacheBytes: 2 ** 32 - 1,
            shapedRunsMax: 0,
        })
        try {
            expect(engine.threads).toBe(1024)
        } finally {
            engine.close()
        }
    })
})
