// The WebAssembly backend's size checks and trap recovery, against a fake
// binding that records its calls; restart.test.ts traps the real module.
import { describe, expect, test } from 'bun:test'
import { createWasmBackend } from '../../../engine/backends/wasm.ts'
import { engineError } from '../../../engine/errors.ts'
import type { BackendOptions } from '../../../engine/Types/backend.types.ts'
import type { WasmBinding } from '../../../wasm/Types/binding.types.ts'

function trap(name = 'RuntimeError'): Error {
    return Object.assign(new Error('unreachable'), { name })
}

/**
 * A binding whose engines log their calls as `<engine>.<method>(<arg>)`
 * and throw `fail` from the next call of `failOn`.
 */
function fakeBinding({ reset = true, batch = false } = {}) {
    const log: string[] = []
    const state = {
        instance: 0,
        engines: 0,
        failOn: undefined as string | undefined,
        fail: trap(),
    }
    class EngineOptions {
        strict = false
        imageCacheBytes: number | undefined
        shapedRunsMax: number | undefined
        rootFontSize: number | undefined
        readonly limits = new Map<string, number>()
        readonly variables: string[] = []
        setLimit(name: string, value: number) {
            this.limits.set(name, value)
        }
        addThemeStylesheet() {}
        addThemeVariable(name: string, value: string) {
            this.variables.push(`${name}=${value}`)
        }
    }
    class Engine {
        readonly id = `e${++state.engines}`
        readonly instance = state.instance
        readonly maxInputBytes: number
        readonly maxAssetBytes: number
        readonly maxFontBytes: number
        constructor(options: EngineOptions) {
            this.maxFontBytes = options.limits.get('maxFontBytes') ?? 1000
            this.maxInputBytes = options.limits.get('maxInputBytes') ?? 1000
            this.maxAssetBytes = options.limits.get('maxAssetBytes') ?? 1000
            log.push(`${this.id}.new(${options.variables.join()})`)
        }
        private call(method: string, argument = ''): string {
            if (this.instance !== state.instance) {
                throw new Error('stale object from a previous instance')
            }
            log.push(`${this.id}.${method}(${argument})`)
            if (state.failOn === method) {
                state.failOn = undefined
                throw state.fail
            }
            return this.id
        }
        registerFont(font: Uint8Array) {
            this.call('registerFont', String(font[0]))
        }
        registerDefaultFont(font: Uint8Array) {
            this.call('registerDefaultFont', String(font[0]))
        }
        render(ir: Uint8Array) {
            return new TextEncoder().encode(this.call('render', String(ir[0])))
        }
        renderDetailed(ir: Uint8Array) {
            const pdf = this.render(ir)
            return { pdf, pageCount: 1, warnings: [], diagnostics: [] }
        }
        renderMarkup(markup: Uint8Array) {
            return this.render(markup)
        }
        renderMarkupDetailed(markup: Uint8Array) {
            return this.renderDetailed(markup)
        }
        stats() {
            this.call('stats')
            return {}
        }
        themeWarnings() {
            return []
        }
        free() {
            log.push(`${this.id}.free()`)
        }
    }
    const binding = {
        irVersion: () => 1,
        engineVersion: () => '0.0.0-fake',
        EngineOptions,
        Engine: batch
            ? Object.assign(Engine, {
                  withFonts(
                      options: EngineOptions,
                      fonts: ReadonlyArray<readonly [Uint8Array, boolean]>,
                  ) {
                      const engine = new Engine(options)
                      const order = fonts.map(
                          ([bytes, isDefault]) =>
                              `${bytes[0]}:${isDefault ? 'default' : 'user'}`,
                      )
                      log.push(`${engine.id}.withFonts(${order.join(',')})`)
                      return engine
                  },
              })
            : Engine,
        markupDebugPaths: () => {
            log.push('markupDebugPaths()')
            return []
        },
        ...(reset && {
            __wbg_reset_state: () => {
                state.instance += 1
                log.push('reset()')
            },
        }),
    }
    // A test double for the generated glue: only what the backend calls.
    return { binding: binding as unknown as WasmBinding, log, state }
}

function backendOptions(
    overrides: Partial<BackendOptions> = {},
): BackendOptions {
    return {
        fonts: [Uint8Array.of(1)],
        defaultFonts: [Uint8Array.of(2)],
        strict: false,
        imageCacheBytes: undefined,
        theme: {
            stylesheets: [],
            variables: [['--color-brand', '#0f766e']],
            rootFontSize: undefined,
        },
        ...overrides,
    }
}

function document(first: number, bytes = 1, assets: number[] = []) {
    return {
        ir: new Uint8Array(bytes).fill(first),
        assets: assets.map((size) => new Uint8Array(size)),
    }
}

const created = ['e1.new(--color-brand=#0f766e)', 'e1.registerFont(1)']

describe('WebAssembly backend: limits before the copy', () => {
    test('oversized fonts never reach WebAssembly memory', () => {
        for (const kind of ['fonts', 'defaultFonts'] as const) {
            const { binding, log } = fakeBinding()
            expect(() =>
                createWasmBackend(
                    binding,
                    backendOptions({
                        [kind]: [new Uint8Array(11)],
                        limits: { maxFontBytes: 10 },
                    }),
                ),
            ).toThrow('LIMIT_EXCEEDED: font has 11 bytes, the limit is 10')
            expect(log).not.toContain('e1.registerFont(0)')
            expect(log).not.toContain('e1.registerDefaultFont(0)')
        }

        const { binding, log } = fakeBinding()
        const backend = createWasmBackend(
            binding,
            backendOptions({ limits: { maxFontBytes: 10 } }),
        )
        log.length = 0
        expect(() => backend.registerFont(new Uint8Array(11))).toThrow(
            'LIMIT_EXCEEDED: font has 11 bytes, the limit is 10',
        )
        expect(log).toEqual([])
        backend.registerFont(new Uint8Array(10))
        expect(log).toEqual(['e1.registerFont(0)'])
    })

    test('oversized documents never reach WebAssembly memory', async () => {
        const { binding, log } = fakeBinding()
        const backend = createWasmBackend(
            binding,
            backendOptions({
                limits: { maxInputBytes: 10, maxAssetBytes: 20 },
            }),
        )
        log.length = 0
        await expect(backend.render(document(7, 11))).rejects.toThrow(
            'LIMIT_EXCEEDED: input has 11 bytes, the limit is 10',
        )
        await expect(
            backend.renderDetailed(document(7, 1, [15, 6])),
        ).rejects.toThrow(
            'LIMIT_EXCEEDED: assets have 21 bytes, the limit is 20',
        )
        // The assets come first, as in the engine.
        expect(() => backend.renderSync(document(7, 11, [21]))).toThrow(
            'LIMIT_EXCEEDED: assets have 21 bytes',
        )
        const markup = { markup: new Uint8Array(11), assets: [] }
        await expect(backend.renderMarkup(markup)).rejects.toThrow(
            'LIMIT_EXCEEDED: input has 11 bytes',
        )
        await expect(backend.renderMarkupDetailed(markup)).rejects.toThrow(
            'LIMIT_EXCEEDED: input has 11 bytes',
        )
        expect(backend.markupDebugPaths(markup.markup)).toEqual([])
        expect(log).toEqual([])

        // At the limits, the documents go through.
        await backend.render(document(7, 10, [10, 10]))
        expect(log).toEqual(['e1.render(7)'])
    })
})

describe('WebAssembly backend: trap recovery', () => {
    test('batches initial and replayed fonts without changing their order', () => {
        const { binding, log, state } = fakeBinding({ batch: true })
        const backend = createWasmBackend(binding, backendOptions())
        backend.registerFont(Uint8Array.of(3))
        expect(log).toEqual([
            'e1.new(--color-brand=#0f766e)',
            'e1.withFonts(1:user,2:default)',
            'e1.registerFont(3)',
        ])
        log.length = 0

        state.failOn = 'render'
        expect(() => backend.renderSync(document(7))).toThrow('INTERNAL')
        backend.renderSync(document(8))
        expect(log).toEqual([
            'e1.render(7)',
            'reset()',
            'e2.new(--color-brand=#0f766e)',
            'e2.withFonts(1:user,2:default,3:user)',
            'e2.render(8)',
        ])
    })

    test('a trap fails its call and the next call runs on a new instance', async () => {
        const { binding, log, state } = fakeBinding()
        const backend = createWasmBackend(binding, backendOptions())
        backend.registerFont(Uint8Array.of(3))
        expect(log).toEqual([
            ...created,
            'e1.registerDefaultFont(2)',
            'e1.registerFont(3)',
        ])
        log.length = 0

        state.failOn = 'render'
        await expect(backend.render(document(7))).rejects.toThrow(
            'INTERNAL: the WebAssembly engine stopped: unreachable',
        )
        expect(log).toEqual(['e1.render(7)', 'reset()'])
        log.length = 0

        // Same options, same fonts in the same order.
        const pdf = await backend.render(document(8))
        expect(new TextDecoder().decode(pdf)).toBe('e2')
        expect(log).toEqual([
            'e2.new(--color-brand=#0f766e)',
            'e2.registerFont(1)',
            'e2.registerDefaultFont(2)',
            'e2.registerFont(3)',
            'e2.render(8)',
        ])
    })

    test('the new instance gets the font bytes as they were registered', async () => {
        const { binding, log, state } = fakeBinding()
        const font = Uint8Array.of(1)
        const later = Uint8Array.of(3)
        const backend = createWasmBackend(
            binding,
            backendOptions({ fonts: [font] }),
        )
        backend.registerFont(later)
        // The caller reuses one buffer and hands the other to a worker.
        font[0] = 7
        structuredClone(later.buffer, { transfer: [later.buffer] })
        expect(later.byteLength).toBe(0)
        state.failOn = 'render'
        await expect(backend.render(document(7))).rejects.toThrow('INTERNAL')
        log.length = 0

        await backend.render(document(8))
        expect(log).toEqual([
            'e2.new(--color-brand=#0f766e)',
            'e2.registerFont(1)',
            'e2.registerDefaultFont(2)',
            'e2.registerFont(3)',
            'e2.render(8)',
        ])
    })

    test('stack overflows trap, engine errors do not', async () => {
        const { binding, log, state } = fakeBinding()
        const backend = createWasmBackend(binding, backendOptions())
        state.failOn = 'render'
        state.fail = engineError('UNSUPPORTED_IMAGE', 'not a PNG')
        await expect(backend.render(document(7))).rejects.toBe(state.fail)
        expect(log).not.toContain('reset()')

        for (const name of ['RangeError', 'InternalError']) {
            state.failOn = 'stats'
            state.fail = trap(name)
            expect(() => backend.stats()).toThrow('INTERNAL')
        }
        expect(log.filter((entry) => entry === 'reset()')).toHaveLength(2)
    })

    test('fonts that failed to register are not registered again', async () => {
        const { binding, log, state } = fakeBinding()
        const backend = createWasmBackend(binding, backendOptions())
        state.failOn = 'registerFont'
        state.fail = engineError('UNSUPPORTED_FONT', 'not a font')
        expect(() => backend.registerFont(Uint8Array.of(9))).toThrow(
            'UNSUPPORTED_FONT',
        )
        state.failOn = 'render'
        state.fail = trap()
        await expect(backend.render(document(7))).rejects.toThrow('INTERNAL')
        log.length = 0
        await backend.render(document(8))
        expect(log).not.toContain('e2.registerFont(9)')
    })

    test('the other engines of the instance move to the new one', async () => {
        const { binding, log, state } = fakeBinding()
        const first = createWasmBackend(binding, backendOptions())
        const second = createWasmBackend(binding, backendOptions())
        state.failOn = 'render'
        await expect(first.render(document(7))).rejects.toThrow('INTERNAL')
        log.length = 0

        const pdf = await second.render(document(8))
        expect(new TextDecoder().decode(pdf)).toBe('e3')
        expect(log.at(-1)).toBe('e3.render(8)')
    })

    test('engines of an earlier instance are never freed', async () => {
        const { binding, log, state } = fakeBinding()
        const trapped = createWasmBackend(binding, backendOptions())
        const idle = createWasmBackend(binding, backendOptions())
        state.failOn = 'render'
        await expect(trapped.render(document(7))).rejects.toThrow('INTERNAL')
        trapped.close()
        idle.close()
        expect(log.filter((entry) => entry.endsWith('.free()'))).toEqual([])

        const fresh = createWasmBackend(binding, backendOptions())
        fresh.close()
        expect(log.at(-1)).toBe('e3.free()')
    })

    test('a trap while the engine is created resets the module', () => {
        const { binding, log, state } = fakeBinding()
        state.failOn = 'registerDefaultFont'
        expect(() => createWasmBackend(binding, backendOptions())).toThrow(
            'INTERNAL: the WebAssembly engine stopped: unreachable',
        )
        expect(log.at(-1)).toBe('reset()')
    })

    test('without a reset function a trapped engine stops', async () => {
        const { binding, log, state } = fakeBinding({ reset: false })
        const backend = createWasmBackend(binding, backendOptions())
        state.failOn = 'render'
        await expect(backend.render(document(7))).rejects.toThrow(
            'INTERNAL: the WebAssembly engine stopped: unreachable',
        )
        log.length = 0
        await expect(backend.render(document(8))).rejects.toThrow(
            'INTERNAL: this WebAssembly engine stopped after an internal error, and its module could not be instantiated again',
        )
        backend.close()
        expect(log).toEqual([])
    })
})
