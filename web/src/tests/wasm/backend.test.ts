// What the WebAssembly backend does besides plain renders: markup, previews,
// fonts after its creation, a stopped module and glue of older builds.
import { describe, expect, mock, test } from 'bun:test'
import { createWasmBackend } from '../../engine/backends/wasm.ts'
import { encodeDocument } from '../../engine/encode.ts'
import type {
    Backend,
    BackendOptions,
} from '../../engine/Types/backend.types.ts'
import { createEngine, document, page, text } from '../../index.ts'
import { knownContent, pagesRequest } from '../../preview/request.ts'
import { PreviewCache } from '../../preview/cache.ts'
import { decodeDrawList } from '../../preview/decode.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import type { WasmBinding } from '../../wasm/Types/binding.types.ts'
import { fixture, notoSans, pageCount } from '../fixtures.ts'
import { installFakeCanvas } from '../preview/fake-canvas.ts'

const options: BackendOptions = {
    fonts: [notoSans],
    defaultFonts: [],
    strict: false,
    imageCacheBytes: undefined,
}
const hebrew = fixture('fonts/NotoSansHebrew-Regular.ttf')
function utf8(value: string) {
    return new TextEncoder().encode(value)
}
function encoded(...lines: string[]) {
    return encodeDocument(
        document(
            {},
            lines.map((line) => page({ size: 'A5' }, [text(line)])),
        ),
    )
}
function markup(...lines: string[]) {
    return {
        markup: utf8(
            `<rpdf-document>${lines
                .map(
                    (line, index) =>
                        `<rpdf-page size="A5"><rpdf-text debug="${index + 1}">${line}</rpdf-text></rpdf-page>`,
                )
                .join('')}</rpdf-document>`,
        ),
        assets: [],
    }
}
const nothing = knownContent(new PreviewCache(), [])
const request = pagesRequest({ first: 0, count: 1 }, 1, nothing)

/** What a draw list shows. Each engine names its faces in its own way. */
async function drawnPages(bytes: Uint8Array): Promise<unknown[]> {
    const { pages } = await decodeDrawList(
        new Uint8Array(bytes),
        nothing,
        new PreviewCache(),
    )
    return Array.from(pages.values(), ({ ops, elements, bytes: size }) =>
        JSON.parse(
            JSON.stringify({ ops, elements, size }, (name, value: unknown) =>
                name === 'key' ? undefined : value,
            ),
        ),
    )
}

async function withBackend(
    changes: Partial<BackendOptions>,
    run: (backend: Backend) => Promise<void> | void,
) {
    const backend = createWasmBackend(await loadWasmBinding(), {
        ...options,
        ...changes,
    })
    try {
        await run(backend)
    } finally {
        backend.close()
    }
}

describe('the WebAssembly backend', () => {
    test('renders markup like the same document', async () => {
        await withBackend({}, async (backend) => {
            const lines = ['First', 'Second'] as const
            const plain = await backend.renderDetailed(encoded(...lines))
            const detailed = await backend.renderMarkupDetailed(
                markup(...lines),
            )
            expect(detailed).toEqual(plain)
            expect(detailed.pageCount).toBe(2)
            expect(await backend.renderMarkup(markup(...lines))).toEqual(
                plain.pdf,
            )
            expect(backend.markupDebugPaths(markup(...lines).markup)).toEqual([
                { path: 'pages[0].children[0]', debug: '1' },
                { path: 'pages[1].children[0]', debug: '2' },
            ])
        })
    })

    test('draws the same preview as the native engine', async () => {
        const removeFakeCanvas = installFakeCanvas()
        const native = await createEngine({
            backend: 'native',
            fonts: [notoSans],
            defaultFont: false,
        })
        try {
            const expected = await native.renderPreview(
                document({}, [page({ size: 'A5' }, [text('Preview')])]),
                { request },
            )
            await withBackend({}, async (backend) => {
                const lists = [
                    await backend.renderPreview(encoded('Preview'), request),
                    await backend.renderMarkupPreview(
                        markup('Preview'),
                        request,
                    ),
                ]
                const drawn = await drawnPages(expected)
                expect(drawn).toHaveLength(1)
                expect(
                    await Promise.all(lists.map(({ pdf }) => drawnPages(pdf))),
                ).toEqual([drawn, drawn])
            })
        } finally {
            removeFakeCanvas()
            await native.close()
        }
    })

    test('uses a font from the moment it is registered', async () => {
        await withBackend({}, async (backend) => {
            const shalom = encoded('שלום')
            const before = await backend.renderDetailed(shalom)
            expect(before.warnings).not.toEqual([])
            expect(backend.stats()).toMatchObject({
                shapedRunMisses: 1,
                rendersActive: 0,
            })
            backend.registerFont(hebrew)
            const { warnings, pdf } = await backend.renderDetailed(shalom)
            expect(warnings).toEqual([])
            expect(pageCount(pdf)).toBe(1)
            expect(() => backend.registerFont(utf8('no font'))).toThrow()
        })
    })

    test('keeps to the script fallback and the limits', async () => {
        const fontFallback = [
            { script: 'Hebr', families: ['Noto Sans Hebrew'], language: 'he' },
        ]
        await withBackend(
            { fonts: [notoSans, hebrew], fontFallback },
            async (backend) => {
                const { warnings } = await backend.renderDetailed(
                    encoded('שלום'),
                )
                expect(warnings).toEqual([])
            },
        )
        const binding = await loadWasmBinding()
        for (const limits of [{ maxPages: -1 }, { maxCats: 1 }])
            expect(() =>
                createWasmBackend(binding, {
                    ...options,
                    limits,
                }),
            ).toThrow('limit')
        await withBackend({ limits: { maxInputBytes: 20 } }, (backend) => {
            expect(backend.markupDebugPaths(markup('One').markup)).toEqual([])
        })
    })
})

function trap(): never {
    throw new WebAssembly.RuntimeError('unreachable')
}

/** The glue of an older build: its engine takes and returns plain values. */
async function olderGlue() {
    const {
        createWasmValues: _,
        resetWasm: _reset,
        ...current
    } = await loadWasmBinding()
    const state = {
        fonts: [] as string[],
        freed: 0,
        /** Runs at the start of every call. */
        onCall: (): void => undefined,
        onCreate: (): void => undefined,
    }
    class Engine {
        readonly maxInputBytes = 100
        readonly maxAssetBytes = 10
        readonly maxFontBytes = 1_000_000
        constructor() {
            state.onCreate()
            state.fonts = []
        }
        registerFont(font: Uint8Array): void {
            state.onCall()
            state.fonts.push(`font ${font.byteLength}`)
        }
        registerDefaultFont(font: Uint8Array): void {
            state.fonts.push(`default ${font.byteLength}`)
        }
        render(input: Uint8Array): Uint8Array {
            state.onCall()
            return input
        }
        renderDetailed(input: Uint8Array) {
            return { pdf: input, pageCount: 1, warnings: [], diagnostics: [] }
        }
        renderMarkup(input: Uint8Array): Uint8Array {
            return input
        }
        renderMarkupDetailed(input: Uint8Array) {
            return this.renderDetailed(input)
        }
        stats() {
            return { shapedRuns: 1 }
        }
        themeWarnings() {
            return []
        }
        free(): void {
            state.freed++
        }
    }
    const reset = mock(() => {})
    const glue = {
        ...current,
        Engine,
        __wbg_reset_state: reset,
        markupDebugPaths: () => [{ path: 'pages[0]', debug: 'page' }],
    }
    return { glue: glue as unknown as WasmBinding, state, reset }
}

function filled(length: number) {
    return new Uint8Array(length)
}
function failure(code: string, message: string) {
    return {
        rentnerpdf: { code, message },
    }
}

describe('glue of an older build', () => {
    test('gets the fonts in order and checked sizes', async () => {
        const { glue, state } = await olderGlue()
        const backend = createWasmBackend(glue, {
            ...options,
            fonts: [filled(10), filled(20)],
            defaultFonts: [filled(30)],
        })
        expect(state.fonts).toEqual(['font 10', 'font 20', 'default 30'])
        backend.registerFont(filled(40))
        expect(state.fonts).toContain('font 40')
        expect(() => backend.registerFont(filled(1_000_001))).toThrow(
            'font has 1000001 bytes, the limit is 1000000',
        )

        const input = filled(100)
        expect(backend.renderSync({ ir: input, assets: [] })).toBe(input)
        const preview = await backend.renderPreview(
            { ir: input, assets: [] },
            request,
        )
        // It has no draw list, so the preview shows the PDF.
        expect(preview.pdf).toBe(input)
        const component = { markup: input, assets: [] }
        expect(
            await backend.renderMarkupPreview(component, request),
        ).toMatchObject({ pdf: input })
        expect(await backend.renderMarkupDetailed(component)).toMatchObject({
            pdf: input,
        })
        await expect(
            backend.render({ ir: filled(101), assets: [] }),
        ).rejects.toMatchObject(
            failure('LIMIT_EXCEEDED', 'input has 101 bytes, the limit is 100'),
        )
        await expect(
            backend.render({ ir: input, assets: [filled(5), filled(6)] }),
        ).rejects.toMatchObject(
            failure('LIMIT_EXCEEDED', 'assets have 11 bytes, the limit is 10'),
        )
        expect(backend.markupDebugPaths(input)).toHaveLength(1)
        expect(backend.markupDebugPaths(filled(101))).toEqual([])
        backend.close()
        expect(state.freed).toBe(1)
    })

    test('returns previews without a report', async () => {
        const { glue } = await olderGlue()
        class Engine
            extends (glue as unknown as { Engine: new () => object }).Engine
        {
            renderPreview(input: Uint8Array): Uint8Array {
                return input
            }
            renderMarkupPreview(input: Uint8Array): Uint8Array {
                return input
            }
        }
        const backend = createWasmBackend(
            { ...glue, Engine } as unknown as WasmBinding,
            options,
        )
        const input = filled(10)
        const expected = {
            pdf: input,
            pageCount: 0,
            warnings: [],
            diagnostics: [],
        }
        expect(
            await backend.renderPreview({ ir: input, assets: [] }, request),
        ).toEqual(expected)
        expect(
            await backend.renderMarkupPreview(
                { markup: input, assets: [] },
                request,
            ),
        ).toEqual(expected)
    })

    test('releases the engine when a font is refused', async () => {
        const { glue, state } = await olderGlue()
        const large = { ...options, fonts: [filled(1_000_001)] }
        expect(() => createWasmBackend(glue, large)).toThrow('font has')
        expect(state.freed).toBe(1)
    })
})

describe('a module that stopped', () => {
    test('starts again with every font registered so far', async () => {
        const { glue, state, reset } = await olderGlue()
        const own = filled(10)
        const backend = createWasmBackend(glue, { ...options, fonts: [own] })
        backend.registerFont(filled(40))
        const input = { ir: filled(1), assets: [] }
        state.onCall = trap
        await expect(backend.render(input)).rejects.toMatchObject(
            failure('INTERNAL', 'the WebAssembly engine stopped: unreachable'),
        )
        expect(reset).toHaveBeenCalledTimes(1)
        state.onCall = () => undefined
        // The caller may reuse its buffer: the backend kept a copy.
        own.fill(1)
        expect(await backend.render(input)).toBe(input.ir)
        expect(state.fonts).toEqual(['font 10', 'font 40'])
        // The engine of the stopped instance is never released.
        expect(state.freed).toBe(0)
        backend.close()
        expect(state.freed).toBe(1)
    })

    test('refuses every call when it cannot start again', async () => {
        const { glue, state, reset } = await olderGlue()
        const backend = createWasmBackend(glue, options)
        const input = { ir: filled(1), assets: [] }
        state.onCall = trap
        await expect(backend.render(input)).rejects.toThrow('unreachable')
        state.onCreate = () => {
            throw new Error('out of memory')
        }
        await expect(backend.render(input)).rejects.toMatchObject(
            failure(
                'INTERNAL',
                'the WebAssembly engine could not be created again: out of memory',
            ),
        )
        state.onCreate = () => undefined
        await expect(backend.render(input)).rejects.toThrow(
            'its module could not be instantiated again',
        )
        backend.close()
        expect(state.freed).toBe(0)
        expect(reset).toHaveBeenCalledTimes(1)
    })

    test('reports a trap while the first engine is created', async () => {
        const { glue, state, reset } = await olderGlue()
        state.onCreate = trap
        expect(() => createWasmBackend(glue, options)).toThrow(
            'the WebAssembly engine stopped: unreachable',
        )
        expect(reset).toHaveBeenCalledTimes(1)
    })

    test('stays stopped without a way to reset it', async () => {
        const { glue, state } = await olderGlue()
        const backend = createWasmBackend(
            { ...glue, __wbg_reset_state: undefined },
            options,
        )
        state.onCall = trap
        const input = { ir: filled(1), assets: [] }
        await expect(backend.render(input)).rejects.toThrow('unreachable')
        state.onCall = () => undefined
        await expect(backend.render(input)).rejects.toThrow(
            'its module could not be instantiated again',
        )
    })
})

describe('the engine options of the glue', () => {
    test('read back as the engine takes them', async () => {
        const { EngineOptions } = await loadWasmBinding()
        const values = new EngineOptions()
        const fontBytes = values.maxFontBytes
        expect(fontBytes).toBeGreaterThan(1_000_000)
        expect(values.strict).toBe(false)
        values.strict = true
        values.imageCacheBytes = 12.9
        values.shapedRunsMax = 3
        values.rootFontSize = 16.1
        expect(values).toMatchObject({
            strict: true,
            imageCacheBytes: 12,
            shapedRunsMax: 3,
            rootFontSize: Math.fround(16.1),
        })
        values.imageCacheBytes = null
        expect(values.imageCacheBytes).toBeUndefined()
        values.setLimit('maxFontBytes', 99.5)
        expect(values.maxFontBytes).toBe(99)
        values.setLimit('maxFontBytes', Infinity)
        expect(values.maxFontBytes).toBe(0xffffffff)
        values.free()
        expect(() => values.strict).toThrow('have been freed')
    })

    test('an engine is gone after its release and after a reset', async () => {
        const binding = await loadWasmBinding()
        const { Engine, EngineOptions } = binding
        const raw = await binding.default()
        function create() {
            const engine = new Engine(new EngineOptions())
            engine.registerDefaultFont(Array.from(notoSans))
            return engine
        }
        const released = create()
        expect(released.stats()).toHaveLength(6)
        released[Symbol.dispose]()
        expect(() => released.stats()).toThrow('no longer available')

        const old = create()
        const other = createWasmBackend(binding, options)
        const expected = await other.render(encoded('Text'))
        binding.resetWasm!()
        expect(await binding.default()).not.toBe(raw)
        expect(() => old.stats()).toThrow('no longer available')
        // Its memory is gone with the instance: nothing is released twice.
        old.free()
        await withBackend({}, async (backend) => {
            expect(await backend.render(encoded('Text'))).toEqual(expected)
        })
    })
})
