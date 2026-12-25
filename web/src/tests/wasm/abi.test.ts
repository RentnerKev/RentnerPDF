import { describe, expect, test } from 'bun:test'
import { compile } from '../../wasm/instance.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import type { WasmBinding } from '../../wasm/Types/binding.types.ts'
import { notoSans, pdfText } from '../fixtures.ts'

const glue = new URL('../../wasm/pkg/rentnerpdf_wasm.js', import.meta.url)
const ir = new TextEncoder().encode(
    '{"v":1,"pages":[{"children":[{"t":"text","text":"Owned PDF"}]}]}',
)

describe('RentnerPDF WebAssembly ABI', () => {
    test('streams WebAssembly when the MIME essence matches', async () => {
        const module = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0)
        const response = new Response(module, {
            headers: { 'Content-Type': ' Application/Wasm ; charset=binary ' },
        })
        // The original response body is streamed without using the
        // arrayBuffer fallback or requiring mutable fetch headers.
        Object.defineProperty(response, 'arrayBuffer', {
            value: () => {
                throw new Error('expected streaming compilation')
            },
        })
        expect(await compile(response)).toBeDefined()
        expect(response.bodyUsed).toBe(true)
    })

    test('retries failed initialization and shares the successful instance', async () => {
        // Isolate the glue's singleton from the other package tests.
        const source = Buffer.from(await Bun.file(glue).text()).toString(
            'base64',
        )
        const binding = (await import(
            `data:text/javascript;base64,${source}`
        )) as WasmBinding
        await expect(
            binding.default({ module_or_path: Uint8Array.of(0) }),
        ).rejects.toThrow()

        const bytes = await Bun.file(
            new URL('rentnerpdf_wasm_bg.wasm', glue),
        ).bytes()
        const first = binding.default({ module_or_path: bytes })
        const second = binding.default({ module_or_path: bytes })
        const [left, right] = await Promise.all([first, second])
        expect(left).toBe(right)
        expect(await binding.default()).toBe(left)
        expect(left.rpdf_abi_version()).toBe(1)
    })

    test('returns an owned PDF and releases buffers after successful and failed calls', async () => {
        const binding = await loadWasmBinding()
        const raw = await binding.default()
        const engine = binding.Engine.withFonts(
            new binding.EngineOptions(),
            Uint8Array.of(0),
            { read: () => notoSans },
        )
        const lengths = Uint32Array.of(ir.byteLength)
        const supplied = ir.slice()
        Object.defineProperty(supplied, 'byteLength', { value: 0 })
        function render() {
            return engine.render(lengths, { read: () => supplied })
        }
        function released() {
            expect(raw.rpdf_result_len(0)).toBe(0)
            expect(raw.rpdf_result_len(1)).toBe(0)
        }

        try {
            const pdf = render()
            const expected = pdf.slice()
            expect(pdfText(pdf)).toStartWith('%PDF-')
            expect(pdf.buffer).not.toBe(raw.memory.buffer)
            released()

            try {
                expect(
                    engine.render(lengths, {
                        read: () => {
                            Object.defineProperty(raw.memory, 'buffer', {
                                value: new ArrayBuffer(0),
                                configurable: true,
                            })
                            return supplied
                        },
                    }),
                ).toEqual(expected)
            } finally {
                Reflect.deleteProperty(raw.memory, 'buffer')
            }

            raw.memory.grow(1)
            const failure = new Error('the byte supplier stopped')
            expect(() =>
                engine.render(lengths, {
                    read: () => {
                        throw failure
                    },
                }),
            ).toThrow(failure)
            released()
            expect(render()).toEqual(expected)
            expect(pdf).toEqual(expected)
            released()
        } finally {
            engine.free()
            engine.free()
        }
    })

    test('raw report callbacks can grow memory while consuming their metadata', async () => {
        const binding = await loadWasmBinding()
        const raw = await binding.default()
        const engine = binding.Engine.withFonts(
            new binding.EngineOptions(),
            Uint8Array.of(0),
            { read: () => notoSans },
        )
        try {
            let pages = 0
            const pdf = engine.renderDetailed(
                Uint32Array.of(ir.byteLength),
                { read: () => ir },
                {
                    pages: (value) => {
                        raw.memory.grow(1)
                        pages = value
                    },
                    warning: () => {},
                    diagnostic: () => {},
                },
            )
            expect(pages).toBe(1)
            expect(pdfText(pdf)).toStartWith('%PDF-')
        } finally {
            engine.free()
        }
    })

    test('rejects malformed control data and discards its error buffer', async () => {
        const raw = await (await loadWasmBinding()).default()
        try {
            const pointer = raw.rpdf_request(1) >>> 0
            expect(pointer).not.toBe(0)
            // Engine creation starts with a one-byte strict-mode flag.
            new Uint8Array(raw.memory.buffer, pointer, 1)[0] = 2
            expect(raw.rpdf_call(2, 0)).toBe(1)
            expect(raw.rpdf_result_len(0)).toBeGreaterThan(0)
            expect(raw.rpdf_result_len(1)).toBe(0)
        } finally {
            raw.rpdf_release()
        }
        expect(raw.rpdf_result_len(0)).toBe(0)
        expect(raw.rpdf_result_ptr(0)).toBe(0)
    })

    test('checks render limits in Rust before requesting bytes from the host', async () => {
        const binding = await loadWasmBinding()
        const options = new binding.EngineOptions()
        options.setLimit('maxInputBytes', 1)
        const engine = new binding.Engine(options)
        let reads = 0
        try {
            expect(() =>
                engine.render(Uint32Array.of(2), {
                    read() {
                        reads += 1
                        return Uint8Array.of(0, 0)
                    },
                }),
            ).toThrow('input has 2 bytes, the limit is 1')
            expect(reads).toBe(0)
        } finally {
            engine.free()
        }
    })
})
