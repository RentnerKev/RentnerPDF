// `createWorkerEngine` against a worker served over a MessageChannel with a
// fake backend: options cross as plain data, the IR and the PDF are
// transferred while the caller's bytes are copied, errors come back with
// code, IR path and JSX source, signals and close() cancel, and fonts
// registered later take their turn with the renders.
import { afterEach, describe, expect, mock, spyOn, test } from 'bun:test'
import { Document, Page, Text } from '../../components/components.ts'
import { engineError, RentnerPdfError } from '../../engine/errors.ts'
import { document, image, page, svg, table, text } from '../../ir/factories.ts'
import { createWorkerEngine } from '../../worker/client.ts'
import { isWorkerRequest, WORKER_PROTOCOL } from '../../worker/protocol.ts'
import { settle } from '../settle.ts'
import {
    pdfOf,
    recordingPort,
    servedWorker,
    type ServedWorker,
} from './fakes.ts'

const served: ServedWorker[] = []

function serve(...options: Parameters<typeof servedWorker>): ServedWorker {
    const worker = servedWorker(...options)
    served.push(worker)
    return worker
}

afterEach(() => {
    for (const worker of served.splice(0)) worker.close()
})

/** Data that never arrives: only a signal ends the evaluation. */
function Pending() {
    return new Promise<never>(() => undefined)
}

const hello = document({ title: 'Hello' }, [page({}, [text('Hello')])])

describe('createWorkerEngine', () => {
    test('passes the cloneable engine options to the worker', async () => {
        const worker = serve()
        const font = new Uint8Array([1, 2, 3])
        await createWorkerEngine({
            worker: worker.port,
            fonts: [font],
            defaultFont: false,
            strict: true,
            cache: { shapedRunsMax: 0, imageBytesMax: 1024 },
            limits: { maxPages: 3, maxNodes: Infinity },
            theme: { '--color-brand': '#0f766e' },
            rootFontSize: 12,
            wasmModule: new URL('https://example.test/engine.wasm'),
            assetBaseUrl: 'https://example.test/rentnerpdf',
        })
        const [init] = worker.log.inits
        expect(init).toMatchObject({
            defaultFont: false,
            wasmModule: 'https://example.test/engine.wasm',
            assetBaseUrl: 'https://example.test/rentnerpdf/',
            settings: {
                strict: true,
                shapedRunsMax: 0,
                imageCacheBytes: 1024,
                limits: { maxPages: 3, maxNodes: Infinity },
                theme: {
                    variables: [['--color-brand', '#0f766e']],
                    rootFontSize: 12,
                },
            },
        })
        expect(Array.from(init?.settings.fonts[0] ?? [])).toEqual([1, 2, 3])
        // Copied, not transferred: the caller's font stays usable.
        expect(font.byteLength).toBe(3)
    })

    test('resolves a relative wasmModule URL against the page, not the worker', async () => {
        const scope = globalThis as { location?: { href: string } }
        const previous = scope.location
        scope.location = { href: 'https://app.example.test/app/index.html' }
        try {
            const worker = serve()
            await createWorkerEngine({
                worker: worker.port,
                wasmModule: 'static/rentnerpdf_wasm_bg.wasm',
            })
            expect(worker.log.inits[0]?.wasmModule).toBe(
                'https://app.example.test/app/static/rentnerpdf_wasm_bg.wasm',
            )
        } finally {
            if (previous === undefined) delete scope.location
            else scope.location = previous
        }
        // Without a page (a MessagePort in Node.js), the string stays.
        const worker = serve()
        await createWorkerEngine({
            worker: worker.port,
            wasmModule: 'static/rentnerpdf_wasm_bg.wasm',
        })
        expect(worker.log.inits[0]?.wasmModule).toBe(
            'static/rentnerpdf_wasm_bg.wasm',
        )
    })

    test('validates the options before the worker is asked', async () => {
        const worker = serve()
        const error = await settle(
            createWorkerEngine({
                worker: worker.port,
                cache: { shapedRunsMax: -1 },
            }),
        )
        expect(error).toBeInstanceOf(RangeError)
        expect(worker.log.inits).toHaveLength(0)
    })

    test.each([
        ['a wrong onWarning', { onWarning: 'log' }, 'onWarning must be'],
        ['a misspelled password', { userPassword: 'x' }, '`userPassword` is'],
    ])('%s stops the own worker', async (_name, options, message) => {
        const terminate = mock(() => undefined)
        const worker = { ...recordingPort(), terminate }
        await expect(
            createWorkerEngine({ worker, ...(options as object) }),
        ).rejects.toThrow(message)
        expect(terminate).toHaveBeenCalledTimes(1)
    })

    test('removes all port listeners before stopping a worker that fails to initialize', async () => {
        const port = recordingPort()
        const attached = new Set<string>()
        let stopped = false
        const creation = settle(
            createWorkerEngine({
                worker: {
                    ...port,
                    addEventListener(type, listener) {
                        attached.add(type)
                        port.addEventListener(type, listener)
                    },
                    removeEventListener(type, listener) {
                        attached.delete(type)
                        port.removeEventListener(type, listener)
                    },
                    terminate() {
                        expect(attached.size).toBe(0)
                        stopped = true
                    },
                },
            }),
        )
        expect(attached).toEqual(new Set(['message', 'messageerror', 'error']))
        port.deliver({
            protocol: WORKER_PROTOCOL,
            type: 'failed',
            id: 1,
            error: { name: 'TypeError', message: 'invalid module' },
        })
        expect(await creation).toMatchObject({ message: 'invalid module' })
        expect(stopped).toBe(true)
    })

    test('reports the theme warnings of the worker engine', async () => {
        const worker = serve({
            themeWarnings: [
                {
                    code: 'INVALID_THEME',
                    message: 'invalid value',
                    path: 'theme.variables',
                },
            ],
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        expect(engine.backend).toBe('wasm')
        // The version the worker's engine reported in `ready`.
        expect(engine.version).toBe('9.8.7-fake')
        expect(engine.themeWarnings).toEqual([
            {
                code: 'INVALID_THEME',
                message: 'invalid value',
                path: 'theme.variables',
            },
        ])
    })

    test('renders elements and IR documents in the worker', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const fromIr = await engine.render(hello)
        const fromJsx = await engine.render(
            <Document title="Hello">
                <Page>
                    <Text>Hello</Text>
                </Page>
            </Document>,
        )
        expect(fromIr).toBeInstanceOf(Uint8Array)
        expect(fromIr.buffer).toBeInstanceOf(ArrayBuffer)
        const json = new TextDecoder().decode(fromIr).slice('%PDF-'.length)
        expect(JSON.parse(json)).toMatchObject({
            meta: { title: 'Hello' },
            pages: [{ children: [{ t: 'text', text: 'Hello' }] }],
        })
        expect(Array.from(fromJsx)).toEqual(Array.from(fromIr))
    })

    test('passes on the progress the worker posts while it renders', async () => {
        const asked: boolean[] = []
        const worker = serve({
            render: (_document, progress) => {
                asked.push(progress !== undefined)
                progress?.(1, -1, -1, 0.1)
                progress?.(2, 1, 2, 0.6)
                progress?.(4, 2, 2, 1)
                return {
                    pdf: pdfOf('two pages'),
                    pageCount: 2,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const updates: unknown[] = []
        const result = await engine.renderDetailed(hello, {
            onProgress: (progress) => updates.push(progress),
        })
        expect(result.pageCount).toBe(2)
        expect(updates).toEqual([
            { stage: 'layout', fraction: 0.1 },
            { stage: 'write', page: 1, pages: 2, fraction: 0.6 },
            { stage: 'done', page: 2, pages: 2, fraction: 1 },
        ])
        // Without a callback the worker is not asked for progress.
        await engine.render(hello)
        expect(asked).toEqual([true, false])
    })

    test('fails with what the progress callback threw, also when the render fails', async () => {
        const worker = serve({
            render: (_document, progress) => {
                progress?.(1, -1, -1, 0.1)
                throw engineError('LIMIT_EXCEEDED', 'too many pages')
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const thrown = new Error('the progress bar is gone')
        const error = await settle(
            engine.render(hello, {
                onProgress: () => {
                    throw thrown
                },
            }),
        )
        expect(error).toBe(thrown)
    })

    test('an abort in the end it reports itself rejects the render', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const controller = new AbortController()
        const error = await settle(
            engine.render(hello, {
                signal: controller.signal,
                onProgress: () => controller.abort(),
            }),
        )
        expect(error).toMatchObject({ code: 'ABORTED' })
    })

    test('reports the end of a render in a worker that posts no progress', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const updates: unknown[] = []
        function onProgress(progress: unknown) {
            updates.push(progress)
        }
        await engine.renderDetailed(hello, { onProgress })
        await engine.render(hello, { onProgress })
        expect(updates).toEqual([
            { stage: 'done', page: 1, pages: 1, fraction: 1 },
            { stage: 'done', fraction: 1 },
        ])
    })

    test('transfers the PDF and copies the caller’s image bytes', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const logo = new Uint8Array([137, 80, 78, 71])
        const doc = document({}, [page({}, [image({ src: logo })])])
        await engine.render(doc)
        await engine.render(doc)
        // The worker's PDF buffers moved to the page instead of a copy.
        expect(worker.log.returned.map((pdf) => pdf.byteLength)).toEqual([0, 0])
        // The logo was copied each time and is still the caller's.
        expect(logo.byteLength).toBe(4)
        expect(
            worker.log.documents.map((sent) =>
                Array.from(sent.assets[0] ?? []),
            ),
        ).toEqual([
            [137, 80, 78, 71],
            [137, 80, 78, 71],
        ])
    })

    test('sends only the bytes of a view into a larger buffer', async () => {
        const worker = serve()
        await using engine = await createWorkerEngine({ worker: worker.port })
        // Like a pooled Node.js Buffer: a small view into a large buffer.
        const pool = new Uint8Array(64 * 1024)
        const logo = pool.subarray(8, 12)
        logo.set([137, 80, 78, 71])
        await engine.render(document({}, [page({}, [image({ src: logo })])]))
        const [received] = worker.log.documents[0]?.assets ?? []
        expect(Array.from(received ?? [])).toEqual([137, 80, 78, 71])
        // Not a clone of the whole pool.
        expect(received?.buffer.byteLength).toBe(4)
        expect(pool.byteLength).toBe(64 * 1024)
        expect(Array.from(logo)).toEqual([137, 80, 78, 71])
    })

    test('transfers exactly the IR and assets created by the encoder', async () => {
        const worker = serve()
        const post = spyOn(worker.port, 'postMessage')
        const engine = await createWorkerEngine({ worker: worker.port })
        const backing = new Uint8Array([0, 1, 2, 3])
        const logo = backing.subarray(1, 3)
        const providedBytes = new TextEncoder().encode('<svg />')
        const svgSource = '<svg width="20" height="10" />'
        const attachment = 'Price €'
        try {
            await engine.render(
                document(
                    {
                        attachments: [
                            { name: 'notes.txt', src: attachment },
                            { name: 'raw.bin', src: backing.buffer },
                        ],
                    },
                    [
                        page({}, [
                            image({ src: logo }),
                            svg({ src: svgSource }),
                            svg({ src: svgSource }),
                            svg({ src: providedBytes.buffer }),
                            table({
                                data: [{ label: 'Käse', amount: 125 }],
                                columns: [
                                    { key: 'label' },
                                    { key: 'amount', sum: true },
                                ],
                            }),
                        ]),
                    ],
                ),
            )
            const [sent, transfer] = post.mock.calls[1] ?? []
            if (
                !isWorkerRequest(sent) ||
                sent.type !== 'render' ||
                !Array.isArray(transfer)
            ) {
                throw new Error('Expected a render and its transfer list')
            }
            const { ir, assets } = sent.document
            // The caller's bytes are copies the encoder made, like the rest.
            expect(transfer).toHaveLength(9)
            expect(transfer.includes(ir.buffer)).toBe(true)
            expect(
                assets.every((asset) => transfer.includes(asset.buffer)),
            ).toBe(true)
            expect(ir.byteLength).toBe(0)
            expect(assets.every((asset) => asset.byteLength === 0)).toBe(true)
            expect(Array.from(backing)).toEqual([0, 1, 2, 3])
            expect(Array.from(logo)).toEqual([1, 2])
            expect(new TextDecoder().decode(providedBytes)).toBe('<svg />')

            const received = worker.log.documents[0]
            expect(received?.assets.map((asset) => asset.byteLength)).toEqual([
                2,
                svgSource.length,
                providedBytes.length,
                5,
                4,
                8,
                9,
                4,
            ])
            expect(new TextDecoder().decode(received?.assets[3])).toBe('Käse')
            expect(new TextDecoder().decode(received?.assets[6])).toBe(
                attachment,
            )
        } finally {
            post.mockRestore()
            await engine.close()
        }
    })

    test('renderDetailed maps warnings and diagnostics with their JSX source', async () => {
        const worker = serve({
            render: () => ({
                pdf: pdfOf('detailed'),
                pageCount: 2,
                warnings: [
                    {
                        code: 'UNKNOWN_CLASS',
                        message: 'unknown class pading-4',
                        path: 'pages[0].children[0]',
                        className: 'pading-4',
                        suggestion: 'p-4',
                    },
                ],
                diagnostics: [
                    {
                        pageIndex: 0,
                        path: 'pages[0].children[0]',
                        reason: 'DOES_NOT_FIT',
                        message: 'moved to the next page',
                    },
                ],
            }),
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Text className="pading-4">Hello</Text>
                </Page>
            </Document>,
        )
        expect(result.pageCount).toBe(2)
        expect(result.warnings[0]).toMatchObject({
            code: 'UNKNOWN_CLASS',
            className: 'pading-4',
            suggestion: 'p-4',
        })
        expect(result.warnings[0]?.source?.fileName).toContain(
            'client.test.tsx',
        )
        expect(result.diagnostics[0]).toMatchObject({ reason: 'DOES_NOT_FIT' })
        expect(result.diagnostics[0]?.source?.fileName).toContain(
            'client.test.tsx',
        )
    })

    test('engine errors become RentnerPdfErrors with path and JSX source', async () => {
        const worker = serve({
            render: () => {
                throw engineError(
                    'UNSUPPORTED_CLASS',
                    'unknown class pading-4',
                    'pages[0].children[0]',
                )
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const error = await settle(
            engine.render(
                <Document>
                    <Page>
                        <Text className="pading-4">Hello</Text>
                    </Page>
                </Document>,
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_CLASS',
            path: 'pages[0].children[0]',
        })
        expect((error as RentnerPdfError).source?.fileName).toContain(
            'client.test.tsx',
        )
    })

    test('component errors stay on the page and never reach the worker', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const reason = new Error('no invoice data')
        function Broken(): never {
            throw reason
        }
        expect(
            await settle(
                engine.render(
                    <Document>
                        <Page>
                            <Broken />
                        </Page>
                    </Document>,
                ),
            ),
        ).toBe(reason)
        expect(worker.log.documents).toHaveLength(0)
    })

    test('a signal stops component evaluation on the page; nothing reaches the worker', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const controller = new AbortController()
        const reason = new Error('newer draft')
        const rendering = settle(
            engine.render(
                <Document>
                    <Page>
                        <Pending />
                    </Page>
                </Document>,
                { signal: controller.signal },
            ),
        )
        await new Promise((resolve) => setTimeout(resolve, 5))
        controller.abort(reason)
        expect(await rendering).toMatchObject({
            code: 'ABORTED',
            cause: reason,
        })
        expect(worker.log.documents).toHaveLength(0)
        // The engine stays usable.
        expect(
            new TextDecoder().decode(await engine.render(hello)),
        ).toStartWith('%PDF-')
    })

    test('a failed engine creation rejects and closes the worker', async () => {
        const worker = serve({
            open: async () => {
                throw engineError('UNSUPPORTED_FONT', 'not a font file')
            },
        })
        const error = await settle(createWorkerEngine({ worker: worker.port }))
        expect(error).toMatchObject({ code: 'UNSUPPORTED_FONT' })
        expect(error).toBeInstanceOf(RentnerPdfError)
    })

    test('a signal cancels renders that wait for the worker', async () => {
        let release: (() => void) | undefined
        const gate = new Promise<void>((resolve) => {
            release = resolve
        })
        // The worker stays busy with the first document until the gate opens.
        const worker = serve({
            render: async () => {
                await gate
                return {
                    pdf: pdfOf('slow'),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const busy = engine.render(hello)
        const controller = new AbortController()
        const reason = new Error('newer input')
        const waiting = settle(
            engine.render(hello, { signal: controller.signal }),
        )
        const busyAborted = new AbortController()
        controller.abort(reason)
        expect(await waiting).toMatchObject({ code: 'ABORTED', cause: reason })
        release?.()
        expect(new TextDecoder().decode(await busy)).toBe('%PDF-slow')
        // The aborted document never reached the worker.
        expect(worker.log.documents).toHaveLength(1)
        busyAborted.abort()
        expect(
            await settle(engine.render(hello, { signal: busyAborted.signal })),
        ).toMatchObject({ code: 'ABORTED' })
    })

    test('a signal rejects a render in the worker at once and drops its result', async () => {
        let release: (() => void) | undefined
        const gate = new Promise<void>((resolve) => {
            release = resolve
        })
        let calls = 0
        const worker = serve({
            render: async () => {
                calls++
                if (calls === 1) await gate
                return {
                    pdf: pdfOf(`render ${calls}`),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const controller = new AbortController()
        const running = settle(
            engine.render(hello, { signal: controller.signal }),
        )
        const next = engine.render(hello)
        await new Promise((resolve) => setTimeout(resolve, 10))
        expect(worker.log.documents).toHaveLength(1)
        controller.abort()
        expect(await running).toMatchObject({ code: 'ABORTED' })
        release?.()
        expect(new TextDecoder().decode(await next)).toBe('%PDF-render 2')
    })

    test('queued renders keep their IR snapshot and only encode it when posted', async () => {
        const entered = Promise.withResolvers<void>()
        const release = Promise.withResolvers<void>()
        const snapped = Promise.withResolvers<void>()
        const worker = serve({
            render: async () => {
                entered.resolve()
                await release.promise
                return {
                    pdf: pdfOf('result'),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        await using engine = await createWorkerEngine({ worker: worker.port })
        const busy = engine.render(hello)
        await entered.promise
        let content = 'queued snapshot'
        const record = document({}, [
            page({}, [
                {
                    t: 'text',
                    get text() {
                        snapped.resolve()
                        return content
                    },
                },
            ]),
        ])
        const encode = spyOn(TextEncoder.prototype, 'encode')
        const controller = new AbortController()
        const stale = settle(
            engine.render(document({ title: 'stale draft' }), {
                signal: controller.signal,
            }),
        )
        const next = engine.render(record)
        try {
            await snapped.promise
            expect(encode).not.toHaveBeenCalled()
            content = 'later mutation'
            controller.abort()
            expect(await stale).toMatchObject({ code: 'ABORTED' })
            release.resolve()
            await Promise.all([busy, next])
            expect(worker.log.documents).toHaveLength(2)
            const posted = worker.log.documents[1]?.ir
            expect(new TextDecoder().decode(posted)).toContain(
                'queued snapshot',
            )
            expect(encode).not.toHaveBeenCalledWith(
                expect.stringContaining('stale draft'),
            )
        } finally {
            release.resolve()
            encode.mockRestore()
        }
    })

    test('queued renders and fonts keep the caller’s bytes as they were at the call', async () => {
        const entered = Promise.withResolvers<void>()
        const release = Promise.withResolvers<void>()
        const snapped = Promise.withResolvers<void>()
        let first = true
        const worker = serve({
            render: async () => {
                if (first) {
                    first = false
                    entered.resolve()
                    await release.promise
                }
                return {
                    pdf: pdfOf('result'),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        await using engine = await createWorkerEngine({ worker: worker.port })
        const busy = engine.render(hello)
        await entered.promise
        const logo = new Uint8Array([137, 80, 78, 71])
        const moved = new Uint8Array([1, 2, 3])
        const font = new Uint8Array([7, 8, 9])
        const waiting = engine.render(
            document({}, [
                page({}, [
                    image({ src: logo }),
                    image({ src: moved }),
                    {
                        t: 'text',
                        // Read once the document is encoded, after its images.
                        get text() {
                            snapped.resolve()
                            return 'snapshot'
                        },
                    },
                ]),
            ]),
        )
        const registered = engine.registerFont(font)
        try {
            await snapped.promise
            // A reused buffer, one handed to another worker, a reused font.
            logo.fill(0)
            structuredClone(moved.buffer, { transfer: [moved.buffer] })
            font.fill(0)
            release.resolve()
            await Promise.all([busy, waiting, registered])
            expect(
                worker.log.documents[1]?.assets.map((asset) =>
                    Array.from(asset),
                ),
            ).toEqual([
                [137, 80, 78, 71],
                [1, 2, 3],
            ])
            expect(worker.log.fonts.map((bytes) => Array.from(bytes))).toEqual([
                [7, 8, 9],
            ])
        } finally {
            release.resolve()
        }
    })

    test('close() rejects pending renders with ABORTED and later calls with ENGINE_CLOSED', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const pending = settle(engine.render(hello))
        const waiting = settle(engine.renderDetailed(hello))
        const closing = engine.close()
        expect(engine.close()).toBe(closing)
        await closing
        for (const error of [await pending, await waiting]) {
            expect(error).toMatchObject({ code: 'ABORTED' })
            expect((error as Error).cause).toMatchObject({
                code: 'ENGINE_CLOSED',
            })
        }
        expect(await settle(engine.renderDetailed(hello))).toMatchObject({
            code: 'ENGINE_CLOSED',
        })
        expect(
            await settle(engine.registerFont(new Uint8Array([1]))),
        ).toMatchObject({ code: 'ENGINE_CLOSED' })
    })

    test('close() stops the worker; Symbol.asyncDispose closes too', async () => {
        let stopped = 0
        const worker = serve()
        const port = Object.assign(worker.port, {
            terminate: () => {
                stopped += 1
            },
        })
        {
            await using engine = await createWorkerEngine({ worker: port })
            await engine.render(hello)
        }
        expect(stopped).toBe(1)
    })

    test('registerFont() takes its turn with the renders and copies the bytes', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const font = new Uint8Array([7, 8, 9])
        const before = engine.render(hello)
        const registered = engine.registerFont(font.buffer)
        const after = engine.render(hello)
        await Promise.all([before, registered, after])
        expect(worker.log.fonts).toHaveLength(1)
        expect([...worker.log.fonts[0]!]).toEqual([7, 8, 9])
        expect(worker.log.fonts[0]).not.toBe(font)
        expect(font.byteLength).toBe(3)
        expect(worker.log.documents).toHaveLength(2)
        await engine.close()
    })

    test('exportPages() copies the source at the call and transfers the PDF', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const source = new Uint8Array([0, 1, 2, 3, 4]).subarray(1, 4)
        const exporting = engine.exportPages(source, {
            pages: [
                { from: 1, to: 3 },
                { pageIndex: 0, rotate: 90 },
            ],
        })
        // The caller reuses the buffer at once.
        source.fill(0)
        const pdf = await exporting
        expect(new TextDecoder().decode(pdf)).toBe(
            '%PDF-1 2 3, pages 1 3 0 0 0 90',
        )
        expect(source.buffer.byteLength).toBe(5)
        expect(worker.log.returned[0]?.byteLength).toBe(0)
        await engine.close()
    })

    test('exportPages() checks its input on the page and stops with its signal', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const source = new Uint8Array([1])
        expect(
            await settle(engine.exportPages(source, { pages: [-1] })),
        ).toMatchObject({ code: 'INVALID_PAGE_SELECTION', path: 'pages[0]' })
        expect(
            await settle(engine.exportPages('file' as never, { pages: [0] })),
        ).toBeInstanceOf(TypeError)
        const reason = new Error('the tab was closed')
        expect(
            await settle(
                engine.exportPages(source, {
                    pages: [0],
                    signal: AbortSignal.abort(reason),
                }),
            ),
        ).toMatchObject({ code: 'ABORTED', cause: reason })
        expect(worker.log.returned).toHaveLength(0)
        await engine.close()
        expect(
            await settle(engine.exportPages(source, { pages: [0] })),
        ).toMatchObject({ code: 'ENGINE_CLOSED' })
    })

    test('mergePdfs() copies every file once and transfers the PDF', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const first = new Uint8Array([1, 2])
        const second = new Uint8Array([3])
        const merging = engine.mergePdfs([
            first,
            { pdf: second, pages: [{ from: 0, to: 2, rotate: 90 }] },
            { pdf: first, pages: [4] },
        ])
        first.fill(0)
        const pdf = await merging
        expect(new TextDecoder().decode(pdf)).toBe(
            '%PDF-1 2 | 3, parts 0 0 1 1 0 2 90 0 1 4 4 0',
        )
        expect([first.byteLength, second.byteLength]).toEqual([2, 1])
        expect(worker.log.returned[0]?.byteLength).toBe(0)
        expect(
            await settle(engine.mergePdfs([{ pdf: first, pages: [] }])),
        ).toMatchObject({ path: 'sources[0].pages' })
        await engine.close()
    })

    test('encrypts what the worker wrote and says `done` afterwards', async () => {
        const worker = serve({
            render: (_document, progress) => {
                progress?.(3, 1, 1, 0.9)
                progress?.(4, 1, 1, 1)
                return {
                    pdf: new TextEncoder().encode('%PDF-rendered'),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        const engine = await createWorkerEngine({ worker: worker.port })
        const encryption = { userPassword: 'open' }
        // Each stage with the PDFs that the worker had written by then.
        const stages: string[] = []
        const all = 0b1101_0011_1100
        const encrypted = `%PDF-%PDF-rendered, open ${all}`
        const detailed = await engine.renderDetailed(<Document />, {
            encryption,
            onProgress: ({ stage }) =>
                stages.push(`${stage} ${worker.log.returned.length}`),
        })
        expect(new TextDecoder().decode(detailed.pdf)).toBe(encrypted)
        expect(detailed.pageCount).toBe(1)
        expect(stages).toEqual(['finish 1', 'done 2'])
        const [rendered, exported, merged] = await Promise.all([
            engine.render(<Document />, { encryption }),
            engine.exportPages(new Uint8Array([1]), { pages: [0], encryption }),
            engine.mergePdfs([new Uint8Array([2])], { encryption }),
        ])
        const texts = [rendered, exported, merged].map((pdf) =>
            new TextDecoder().decode(pdf),
        )
        expect(texts).toEqual([
            encrypted,
            `%PDF-%PDF-1, pages 0 0 0, open ${all}`,
            `%PDF-%PDF-2, parts 0 0, open ${all}`,
        ])
        // The worker keeps no copy.
        for (const { byteLength } of worker.log.returned)
            expect(byteLength).toBe(0)
        await engine.close()
    })

    test('checks an encryption before the worker renders', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        expect(
            await settle(
                engine.render(<Document />, {
                    encryption: { userPassword: '' },
                }),
            ),
        ).toBeInstanceOf(TypeError)
        expect(
            await settle(
                engine.render(
                    <Document standard="pdf-a-3b" creationDate={new Date(0)} />,
                    { encryption: { userPassword: 'open' } },
                ),
            ),
        ).toMatchObject({ code: 'STANDARD_VIOLATION' })
        expect(worker.log.documents).toHaveLength(0)
        await engine.close()
    })

    test('getInvoiceFile() copies the source at the call and transfers the XML', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const source = new TextEncoder().encode(' <xml> ').subarray(1, 6)
        const reading = engine.getInvoiceFile(source)
        // The caller reuses the buffer at once.
        source.fill(0)
        const file = await reading
        expect(file?.name).toBe('factur-x.xml')
        expect(new TextDecoder().decode(file?.xml)).toBe('<xml>')
        expect(file?.xml.buffer).toBeInstanceOf(ArrayBuffer)
        expect(worker.log.returned[0]?.byteLength).toBe(0)
        expect(await engine.getInvoiceFile(new ArrayBuffer(0))).toBeUndefined()
        expect(
            await settle(engine.getInvoiceFile('file' as never)),
        ).toBeInstanceOf(TypeError)
        const reason = new Error('the upload was cancelled')
        expect(
            await settle(
                engine.getInvoiceFile(source, {
                    signal: AbortSignal.abort(reason),
                }),
            ),
        ).toMatchObject({ code: 'ABORTED', cause: reason })
        await engine.close()
        expect(await settle(engine.getInvoiceFile(source))).toMatchObject({
            code: 'ENGINE_CLOSED',
        })
    })

    test('exportPages() fails at once with a worker that does not know it', async () => {
        const port = recordingPort()
        const creation = createWorkerEngine({ worker: port })
        // A worker of an older version: it renders, but ignores an export.
        port.deliver({
            protocol: WORKER_PROTOCOL,
            type: 'ready',
            id: 1,
            version: '1.3.0',
            themeWarnings: [],
        })
        const engine = await creation
        const exporting = engine.exportPages(new Uint8Array([1]), {
            pages: [0],
        })
        expect(await settle(exporting)).toMatchObject({
            message:
                'the render worker has version 1.3.0, which cannot export pages: update its script',
        })
        expect(
            await settle(engine.mergePdfs([new Uint8Array(1)])),
        ).toMatchObject({
            message:
                'the render worker has version 1.3.0, which cannot merge PDFs: update its script',
        })
        expect(
            await settle(engine.getInvoiceFile(new Uint8Array(1))),
        ).toMatchObject({
            message:
                'the render worker has version 1.3.0, which cannot read invoice files: update its script',
        })
        // It would ignore the password and return a PDF that anybody can open.
        const encryption = { userPassword: 'open' }
        const [first, ...others] = await Promise.all([
            settle(engine.render(<Document />, { encryption })),
            settle(engine.renderDetailed(<Document />, { encryption })),
            settle(engine.mergePdfs([new Uint8Array(1)], { encryption })),
        ])
        expect(first).toMatchObject({
            message:
                'the render worker has version 1.3.0, which cannot encrypt PDFs: update its script',
        })
        expect(others).toEqual([first, first])
        expect(port.posted.map(({ type }) => type)).toEqual(['init'])
        await engine.close()
    })

    test('registerFont() failures are RentnerPdfErrors', async () => {
        const worker = serve()
        const engine = await createWorkerEngine({ worker: worker.port })
        const error = await settle(
            engine.registerFont(new TextEncoder().encode('not a font')),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'UNSUPPORTED_FONT' })
        expect(await settle(engine.registerFont('font.ttf'))).toBeInstanceOf(
            TypeError,
        )
        await engine.close()
    })
})
