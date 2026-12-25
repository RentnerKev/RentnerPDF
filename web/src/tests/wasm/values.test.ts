// Real WebAssembly value boundaries: use views whose visible bytes begin
// after unrelated prefix data, then compare them with the same plain values.
import { describe, expect, test } from 'bun:test'
import { createWasmBackend } from '../../engine/backends/wasm.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type { BackendOptions } from '../../engine/Types/backend.types.ts'
import { image, text } from '../../index.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import { fixture, notoSans } from '../fixtures.ts'

function options(limits?: BackendOptions['limits']): BackendOptions {
    return {
        fonts: [notoSans],
        defaultFonts: [],
        strict: false,
        imageCacheBytes: undefined,
        limits,
    }
}

/** A copy of bytes in a view with an unrelated prefix and suffix. */
function padded(bytes: Uint8Array): Uint8Array {
    const storage = new Uint8Array(bytes.byteLength + 7)
    storage.set(bytes, 3)
    return storage.subarray(3, 3 + bytes.byteLength)
}

/** A real Uint8Array view whose ordinary size properties are shadowed. */
function shadowed(bytes: Uint8Array): Uint8Array {
    const view = padded(bytes)
    Object.defineProperties(view, {
        length: { value: 0 },
        byteLength: { value: 0 },
    })
    return view
}

async function caught(run: () => Promise<unknown>): Promise<unknown> {
    return run().catch((error: unknown) => error)
}

/** A valid root also used by the React markup component tests. */
function markupBytes(): Uint8Array {
    return new TextEncoder().encode(
        '<rpdf-document><rpdf-page><rpdf-text>Body</rpdf-text></rpdf-page></rpdf-document>',
    )
}

describe('WebAssembly value boundaries', () => {
    test('renders offset document and ordered asset views like plain buffers', async () => {
        const binding = await loadWasmBinding()
        const backend = createWasmBackend(binding, options())
        const encoded = encodeDocument({
            pages: [
                {
                    children: [
                        text('First image'),
                        image({ src: fixture('images/rgb.png') }),
                        text('Second image'),
                        image({ src: fixture('images/rgba.png') }),
                    ],
                },
            ],
        })

        try {
            const plain = await backend.renderDetailed(encoded)
            const offset = await backend.renderDetailed({
                ir: padded(encoded.ir),
                assets: encoded.assets.map(padded),
            })
            const shadowedViews = await backend.renderDetailed({
                ir: shadowed(encoded.ir),
                assets: encoded.assets.map(shadowed),
            })

            expect(offset.pageCount).toBe(plain.pageCount)
            expect(offset.warnings).toEqual(plain.warnings)
            expect(offset.diagnostics).toEqual(plain.diagnostics)
            expect(Buffer.compare(offset.pdf, plain.pdf)).toBe(0)
            expect(Buffer.compare(shadowedViews.pdf, plain.pdf)).toBe(0)

            const markup = markupBytes()
            const plainMarkup = await backend.renderMarkup({
                markup,
                assets: [],
            })
            const offsetMarkup = await backend.renderMarkup({
                markup: padded(markup),
                assets: [],
            })
            expect(Buffer.compare(offsetMarkup, plainMarkup)).toBe(0)
        } finally {
            backend.close()
        }
    })

    test('measures actual view sizes when length and byteLength are shadowed', async () => {
        const binding = await loadWasmBinding()
        const backend = createWasmBackend(
            binding,
            options({ maxInputBytes: 8, maxAssetBytes: 8 }),
        )
        const encoded = encodeDocument({
            pages: [
                {
                    children: [image({ src: fixture('images/rgb.png') })],
                },
            ],
        })

        try {
            const inputError = await caught(() =>
                backend.render({ ir: shadowed(encoded.ir), assets: [] }),
            )
            expect(inputError).toMatchObject({
                rentnerpdf: {
                    code: 'LIMIT_EXCEEDED',
                    message: `input has ${encoded.ir.byteLength} bytes, the limit is 8`,
                },
            })

            const assetBytes = encoded.assets.reduce(
                (total, asset) => total + asset.byteLength,
                0,
            )
            const assetError = await caught(() =>
                backend.render({
                    ir: encoded.ir,
                    assets: encoded.assets.map(shadowed),
                }),
            )
            expect(assetError).toMatchObject({
                rentnerpdf: {
                    code: 'LIMIT_EXCEEDED',
                    message: `assets have ${assetBytes} bytes, the limit is 8`,
                },
            })

            const invalid = await caught(() =>
                backend.render({
                    ir: padded(new TextEncoder().encode('{"v":7}')),
                    assets: [],
                }),
            )
            expect(invalid).toMatchObject({
                rentnerpdf: { code: 'INVALID_DOCUMENT', path: 'v' },
            })

            const channelBackend = createWasmBackend(binding, options())
            const badChannel = await caught(() =>
                channelBackend.renderMarkup({
                    markup: markupBytes(),
                    assets: [],
                    channel: { text: 0 },
                }),
            )
            channelBackend.close()
            expect(badChannel).toMatchObject({
                rentnerpdf: {
                    code: 'INVALID_DOCUMENT',
                    path: 'channel.text',
                },
            })
        } finally {
            backend.close()
        }
    })
})
