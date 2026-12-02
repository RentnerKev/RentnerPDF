import { describe, expect, spyOn, test } from 'bun:test'
import { createBackend } from '../../engine/backend.ts'
import { createEngine } from '../../index.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import { notoSans } from '../fixtures.ts'

const options = {
    fonts: [notoSans],
    defaultFonts: [],
    strict: false,
    imageCacheBytes: undefined,
}

const missingAddon = () => {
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
            const first = await createBackend(
                'auto',
                options,
                undefined,
                loaders,
            )
            const second = await createBackend(
                'auto',
                options,
                undefined,
                loaders,
            )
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
        await expect(
            createBackend('native', options, undefined, loaders),
        ).rejects.toThrow('no native binding for test-os')
    })

    test('without any engine the error keeps both causes', async () => {
        const error = await createBackend('auto', options, undefined, {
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
        const { nativeBinding } = await import('../../native/loader.ts')
        const wasm = await loadWasmBinding()
        const loaders = {
            native: () => ({ ...nativeBinding(), irVersion: () => 7 }),
            wasm: async () => ({ ...wasm, irVersion: () => 7 }),
        }
        for (const backend of ['native', 'wasm'] as const) {
            // oxlint-disable-next-line no-await-in-loop -- one backend at a time
            await expect(
                createBackend(backend, options, undefined, loaders),
            ).rejects.toThrow(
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
