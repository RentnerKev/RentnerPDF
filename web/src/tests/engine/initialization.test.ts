import { expect, spyOn, test } from 'bun:test'
import * as backendModule from '../../engine/backend.ts'
import { createEngine } from '../../engine/create-engine.ts'
import * as fontsModule from '../../engine/default-fonts.ts'
import { engineError } from '../../engine/errors.ts'

test('engine starts loading its backend while the bundled fonts are pending', async () => {
    const loading = Promise.withResolvers<Uint8Array[]>()
    const fonts = spyOn(fontsModule, 'loadDefaultFonts').mockReturnValue(
        loading.promise,
    )
    const failure = engineError('INTERNAL', 'test backend construction failed')
    const bundled = [new Uint8Array([1, 2, 3])]
    function construct(options: {
        defaultFonts: readonly Uint8Array[]
    }): never {
        expect(options.defaultFonts).toBe(bundled)
        throw failure
    }
    const backend = spyOn(backendModule, 'loadBackend').mockResolvedValue(
        construct,
    )
    try {
        const opening = createEngine({ backend: 'wasm' })
        const fontCalls = [...fonts.mock.calls]
        const backendCalls = [...backend.mock.calls]
        loading.resolve(bundled)
        await expect(opening).rejects.toMatchObject({
            code: 'INTERNAL',
            cause: failure,
        })
        expect(fontCalls).toEqual([[undefined]])
        expect(backendCalls).toEqual([
            ['wasm', { module: undefined, assetBaseUrl: undefined }],
        ])
    } finally {
        backend.mockRestore()
        fonts.mockRestore()
    }
})

test('a bundled font failure still wins when the backend fails first', async () => {
    const loading = Promise.withResolvers<Uint8Array[]>()
    const fonts = spyOn(fontsModule, 'loadDefaultFonts').mockReturnValue(
        loading.promise,
    )
    const backend = spyOn(backendModule, 'loadBackend').mockRejectedValue(
        new Error('backend loading failed'),
    )
    try {
        const opening = createEngine({ backend: 'wasm' })
        const failure = new Error('default fonts could not load')
        loading.reject(failure)
        await expect(opening).rejects.toBe(failure)
    } finally {
        backend.mockRestore()
        fonts.mockRestore()
    }
})
