import { expect, spyOn, test } from 'bun:test'
import { resolveObjectURL } from 'node:buffer'
import * as React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { Document } from '../../../components/components.ts'
import type { RenderInput } from '../../../engine/Types/engine.types.ts'
import type { RenderResult } from '../../../engine/Types/render-result.types.ts'
import { document } from '../../../ir/factories.ts'
import { createElement as pdfElement } from '../../../jsx/element.ts'
import { PdfPreview } from '../../../react/Components/PdfPreview/PdfPreview.ts'
import type {
    PdfRenderer,
    PdfRendererSource,
    UsePdfState,
} from '../../../react/Types/preview.types.ts'
import { usePdf } from '../../../react/Hooks/usePdf.ts'
import { eventually } from '../../engine/batch-documents.ts'
import {
    replaceWorker,
    type StartedFakeWorker,
} from '../../worker/fake-worker.ts'
import { withReactRoot } from '../client-root.ts'

const { Activity, StrictMode, act, createElement, useEffect, useLayoutEffect } =
    React

const pdf: RenderResult = {
    pdf: new TextEncoder().encode('%PDF-preview'),
    pageCount: 2,
    warnings: [{ code: 'UNKNOWN_CLASS', message: 'Unknown class' }],
    diagnostics: [
        {
            pageIndex: 0,
            path: 'pages[0]',
            reason: 'DOES_NOT_FIT',
            message: 'Moved to another page',
        },
    ],
    imageDiagnostics: [],
}

// React exposes act() in its development build.
const production = process.env.NODE_ENV === 'production'
const clientTest = test.skipIf(production)
const activityTest = test.skipIf(production || Activity === undefined)

/** Waits until `condition` holds, and fails instead of waiting forever. */
async function until(condition: () => boolean): Promise<void> {
    if (!(await eventually(condition, 5000)))
        throw new Error(`Still not true: ${String(condition)}`)
}

/** How many documents a started worker of the package got. */
function rendersIn(worker: StartedFakeWorker | undefined): number {
    return worker?.posted.filter(({ type }) => type === 'render').length ?? 0
}

clientTest(
    'usePdf clears completed and failed state, revokes URLs and ignores late work',
    async () => {
        const calls: {
            signal?: AbortSignal
            completion: ReturnType<typeof Promise.withResolvers<RenderResult>>
        }[] = []
        const engine: PdfRenderer = {
            renderDetailed: (_input, options) => {
                const completion = Promise.withResolvers<RenderResult>()
                calls.push({
                    ...(options?.signal === undefined
                        ? {}
                        : { signal: options.signal }),
                    completion,
                })
                return completion.promise
            },
        }
        let actual: UsePdfState | undefined
        let lastUrl: string | undefined
        function Probe({ input }: { input: RenderInput | null | undefined }) {
            const { state } = usePdf(input, { engine, debounceMs: 0 })
            useEffect(() => {
                actual = state
            }, [state])
            return null
        }
        await withReactRoot(async (root) => {
            function show(input: RenderInput | null | undefined) {
                return act(() =>
                    root.render(
                        createElement(
                            StrictMode,
                            null,
                            createElement(Probe, { input }),
                        ),
                    ),
                )
            }
            const idle: UsePdfState = {
                status: 'idle',
                warnings: [],
                diagnostics: [],
            }

            await show(document({ title: 'Initial' }))
            await act(() => Bun.sleep(5))
            expect(calls).toHaveLength(1)
            await act(async () => {
                calls[0]?.completion.resolve(pdf)
            })
            expect(actual).toMatchObject({
                status: 'done',
                pdf: pdf.pdf,
                pageCount: pdf.pageCount,
                warnings: pdf.warnings,
                diagnostics: pdf.diagnostics,
            })
            const firstUrl = actual?.url
            expect(firstUrl).toBeDefined()
            expect(resolveObjectURL(firstUrl ?? '')).toBeInstanceOf(Blob)

            await show(document({ title: 'Invalid' }))
            await act(() => Bun.sleep(5))
            const error = new Error('render failed')
            await act(async () => {
                calls[1]?.completion.reject(error)
            })
            expect(actual).toMatchObject({
                status: 'failed',
                error,
                url: firstUrl,
            })

            await show(null)
            expect(actual).toEqual(idle)
            expect(resolveObjectURL(firstUrl ?? '')).toBeUndefined()

            await show(document({ title: 'Late' }))
            await act(() => Bun.sleep(5))
            expect(calls).toHaveLength(3)
            await show(undefined)
            expect(calls[2]?.signal?.aborted).toBe(true)
            await act(async () => {
                calls[2]?.completion.resolve(pdf)
            })
            expect(actual).toEqual(idle)

            await show(document({ title: 'After clearing' }))
            await act(() => Bun.sleep(5))
            expect(calls).toHaveLength(4)
            await act(async () => {
                calls[3]?.completion.resolve(pdf)
            })
            lastUrl = actual?.url
            expect(resolveObjectURL(lastUrl ?? '')).toBeInstanceOf(Blob)
        })
        expect(resolveObjectURL(lastUrl ?? '')).toBeUndefined()
    },
)

clientTest(
    'usePdf allocates no URL when a completed render clears before commit',
    async () => {
        const objectUrl = spyOn(URL, 'createObjectURL')
        const completion = Promise.withResolvers<RenderResult>()
        const engine: PdfRenderer = { renderDetailed: () => completion.promise }
        function Probe({ input }: { input: RenderInput | null }) {
            usePdf(input, { engine, debounceMs: 0 })
            return null
        }
        try {
            await withReactRoot(async (root) => {
                function show(input: RenderInput | null) {
                    root.render(createElement(Probe, { input }))
                }
                await act(() => show(document({ title: 'Pending' })))
                await act(() => Bun.sleep(5))
                await act(async () => {
                    completion.resolve(pdf)
                    await completion.promise
                    show(null)
                })
                expect(objectUrl).not.toHaveBeenCalled()
            })
        } finally {
            for (const { value } of objectUrl.mock.results) {
                if (typeof value === 'string') URL.revokeObjectURL(value)
            }
            objectUrl.mockRestore()
        }
    },
)

clientTest(
    'usePdf allocates no URL when a completed render unmounts before commit',
    async () => {
        const objectUrl = spyOn(URL, 'createObjectURL')
        const completion = Promise.withResolvers<RenderResult>()
        const engine: PdfRenderer = { renderDetailed: () => completion.promise }
        function Probe() {
            usePdf(document({ title: 'Pending' }), { engine, debounceMs: 0 })
            return null
        }
        try {
            await withReactRoot(async (root) => {
                await act(() => root.render(createElement(Probe)))
                await act(() => Bun.sleep(5))
                await act(async () => {
                    completion.resolve(pdf)
                    await completion.promise
                    root.render(null)
                })
                expect(objectUrl).not.toHaveBeenCalled()
            })
        } finally {
            for (const { value } of objectUrl.mock.results) {
                if (typeof value === 'string') URL.revokeObjectURL(value)
            }
            objectUrl.mockRestore()
        }
    },
)

activityTest(
    'usePdf recreates committed URLs when a Strict Mode Activity is revealed',
    async () => {
        const completion = Promise.withResolvers<RenderResult>()
        let renders = 0
        const engine: PdfRenderer = {
            renderDetailed() {
                renders += 1
                return completion.promise
            },
        }
        let visibleUrl: string | undefined
        const expiredUrls: string[] = []
        function Probe() {
            const { state } = usePdf(document({ title: 'Activity' }), {
                engine,
                debounceMs: 0,
            })
            useLayoutEffect(() => {
                visibleUrl = state.url
                if (
                    state.url !== undefined &&
                    resolveObjectURL(state.url) === undefined
                ) {
                    expiredUrls.push(state.url)
                }
            }, [state.url])
            return null
        }
        await withReactRoot(async (root) => {
            function show(mode: 'visible' | 'hidden') {
                return act(() =>
                    root.render(
                        createElement(
                            StrictMode,
                            null,
                            createElement(Activity, {
                                mode,
                                children: createElement(Probe),
                            }),
                        ),
                    ),
                )
            }
            await show('visible')
            await act(() => Bun.sleep(5))
            await act(async () => {
                completion.resolve(pdf)
                await completion.promise
            })
            const firstUrl = visibleUrl
            expect(resolveObjectURL(firstUrl ?? '')).toBeInstanceOf(Blob)

            await show('hidden')
            expect(resolveObjectURL(firstUrl ?? '')).toBeUndefined()

            await show('visible')
            await act(() => Bun.sleep(5))
            expect(renders).toBe(1)
            expect(visibleUrl).not.toBe(firstUrl)
            expect(resolveObjectURL(visibleUrl ?? '')).toBeInstanceOf(Blob)
        })
        expect(resolveObjectURL(visibleUrl ?? '')).toBeUndefined()
        expect(expiredUrls).toEqual([])
    },
)

clientTest(
    'usePdf keeps rendering across inline factory changes and uses the latest factory next time',
    async () => {
        const pending = Promise.withResolvers<RenderResult>()
        let firstSignal: AbortSignal | undefined
        const first: PdfRenderer = {
            renderDetailed: (_input, options) => {
                firstSignal = options?.signal
                return pending.promise
            },
        }
        const second: PdfRenderer = { renderDetailed: async () => pdf }
        const factories: PdfRenderer[] = []
        function Probe({
            title,
            renderer,
        }: {
            title: string
            renderer: PdfRenderer
        }) {
            usePdf(document({ title }), {
                engine: () => {
                    factories.push(renderer)
                    return renderer
                },
                debounceMs: 0,
            })
            return null
        }
        await withReactRoot(async (root) => {
            function show(title: string, renderer: PdfRenderer) {
                return act(() =>
                    root.render(createElement(Probe, { title, renderer })),
                )
            }
            await show('Initial', first)
            await act(() => Bun.sleep(5))
            expect(factories).toEqual([first])

            await show('Initial', second)
            await act(() => Bun.sleep(5))
            expect(firstSignal?.aborted).toBe(false)
            expect(factories).toEqual([first])

            await act(async () => {
                pending.resolve(pdf)
                await pending.promise
            })
            await show('Next', second)
            await act(() => Bun.sleep(5))
            expect(factories).toEqual([first, second])
        })
    },
)

clientTest(
    'usePdf restarts when a renderer value or promise changes',
    async () => {
        const firstEngine: PdfRenderer = { renderDetailed: async () => pdf }
        const secondEngine: PdfRenderer = {
            renderDetailed: async () => ({ ...pdf, pageCount: 3 }),
        }
        let actual: UsePdfState | undefined
        function Probe({ engine }: { engine: PdfRendererSource }) {
            const { state } = usePdf(document({ title: 'Same' }), {
                engine,
                debounceMs: 0,
            })
            useEffect(() => {
                actual = state
            }, [state])
            return null
        }
        await withReactRoot(async (root) => {
            await act(() =>
                root.render(createElement(Probe, { engine: firstEngine })),
            )
            await act(() => Bun.sleep(5))
            const firstUrl = actual?.url
            expect(actual).toMatchObject({ status: 'done', pageCount: 2 })
            expect(resolveObjectURL(firstUrl ?? '')).toBeInstanceOf(Blob)

            const second = Promise.resolve(secondEngine)
            await act(() =>
                root.render(createElement(Probe, { engine: second })),
            )
            await act(() => Bun.sleep(5))
            expect(actual).toMatchObject({ status: 'done', pageCount: 3 })
            expect(actual?.url).not.toBe(firstUrl)
            expect(resolveObjectURL(actual?.url ?? '')).toBeInstanceOf(Blob)
            expect(resolveObjectURL(firstUrl ?? '')).toBeUndefined()
        })
    },
)

clientTest(
    'usePdf restarts between the engine of the page and a callback',
    async () => {
        const own: PdfRenderer = { renderDetailed: async () => pdf }
        const fake = replaceWorker()
        let actual: UsePdfState | undefined
        function Probe({ isOwn }: { isOwn: boolean }) {
            const { state } = usePdf(document({ title: 'Same' }), {
                engine: isOwn ? () => own : undefined,
                debounceMs: 0,
            })
            useEffect(() => {
                actual = state
            }, [state])
            return null
        }
        /** Renders in the worker once it got that many documents. */
        async function answer(renders: number): Promise<void> {
            const [worker] = fake.started
            await until(() => rendersIn(worker) === renders)
            worker?.rendered(pdf.pdf)
            await Bun.sleep(5)
        }
        try {
            await withReactRoot(async (root) => {
                async function show(
                    isOwn: boolean,
                    pageCount: number,
                    work: () => Promise<void> = () => Bun.sleep(5),
                ) {
                    await act(() =>
                        root.render(createElement(Probe, { isOwn })),
                    )
                    await act(work)
                    expect(actual).toMatchObject({ status: 'done', pageCount })
                }
                await show(false, 1, async () => {
                    await until(() => fake.started.length === 1)
                    fake.started[0]?.ready()
                    await answer(1)
                })
                await show(true, 2)
                expect(rendersIn(fake.started[0])).toBe(1)
                await show(false, 1, () => answer(2))
            })
        } finally {
            // The module keeps the engine of the page until it breaks.
            fake.started[0]?.fail('the test is over')
            await Bun.sleep(0)
            fake.restore()
        }
    },
)

function DatedDocument({ date }: { date: Date }) {
    return pdfElement(Document, { title: String(date.getTime()) })
}

clientTest(
    'usePdf keeps fresh dates with equal timestamps from restarting the render',
    async () => {
        let renders = 0
        const engine: PdfRenderer = {
            renderDetailed: async () => {
                renders += 1
                return pdf
            },
        }
        function Probe({ timestamp }: { timestamp: number }) {
            usePdf(pdfElement(DatedDocument, { date: new Date(timestamp) }), {
                engine,
                debounceMs: 0,
            })
            return null
        }
        await withReactRoot(async (root) => {
            await act(() => root.render(createElement(Probe, { timestamp: 0 })))
            await act(() => Bun.sleep(5))
            expect(renders).toBe(1)
            await act(() =>
                root.render(createElement(Probe, { timestamp: NaN })),
            )
            await act(() => Bun.sleep(5))
            expect(renders).toBe(2)
        })
    },
)

function unusedEngine(): never {
    throw new Error('A missing document must never need an engine')
}

test('a server renders the fallback and starts no worker without an engine', () => {
    const fake = replaceWorker()
    try {
        const markup = renderToStaticMarkup(
            createElement(PdfPreview, {
                document: document({ title: 'Invoice' }),
                fallback: createElement('p', null, 'Rendering'),
            }),
        )
        expect(markup).toBe('<p>Rendering</p>')
        expect(fake.started).toEqual([])
    } finally {
        fake.restore()
    }
})

clientTest(
    'usePdf and PdfPreview share one worker of the package without an engine',
    async () => {
        const fake = replaceWorker()
        let actual: UsePdfState | undefined
        function Probe() {
            const { state } = usePdf(document({ title: 'One' }))
            useEffect(() => {
                actual = state
            }, [state])
            return createElement(PdfPreview, {
                document: document({ title: 'Two' }),
                debounceMs: 0,
            })
        }
        try {
            await withReactRoot(async (root) => {
                // Checked before the wait, in which the timers may run.
                const mounted = act(() => root.render(createElement(Probe)))
                expect(fake.started).toEqual([])
                await mounted
                await act(async () => {
                    await until(() => fake.started.length === 1)
                    const [worker] = fake.started
                    worker?.ready()
                    // One render at a time runs in the worker.
                    await until(() => rendersIn(worker) === 1)
                    worker?.rendered(pdf.pdf)
                    await until(() => rendersIn(worker) === 2)
                    worker?.rendered(pdf.pdf)
                    await Bun.sleep(5)
                })
                expect(actual).toMatchObject({ status: 'done', pageCount: 1 })
                expect(fake.started).toHaveLength(1)
            })
        } finally {
            const [worker] = fake.started
            // The module keeps the engine of the page until it breaks.
            worker?.fail('the test is over')
            await Bun.sleep(0)
            fake.restore()
            expect(worker?.terminated).toBe(true)
        }
    },
)

test('PdfPreview shows the fallback for both missing document inputs', () => {
    for (const input of [null, undefined]) {
        const markup = renderToStaticMarkup(
            createElement(PdfPreview, {
                document: input,
                engine: unusedEngine,
                fallback: createElement('p', null, 'No PDF'),
            }),
        )
        expect(markup).toBe('<p>No PDF</p>')
    }
})

/** An engine whose renders the test completes. */
function pendingEngine() {
    const renders: ReturnType<typeof Promise.withResolvers<RenderResult>>[] = []
    const engine: PdfRenderer = {
        renderDetailed() {
            const completion = Promise.withResolvers<RenderResult>()
            renders.push(completion)
            return completion.promise
        },
    }
    return { engine, renders }
}

clientTest(
    'PdfPreview shows an error in place of the fallback until a render succeeds',
    async () => {
        const { engine, renders } = pendingEngine()
        const reported: unknown[] = []
        await withReactRoot(async (root, container) => {
            async function show(input: RenderInput | null) {
                await act(() =>
                    root.render(
                        createElement(PdfPreview, {
                            document: input,
                            engine,
                            debounceMs: 0,
                            fallback: createElement('p', null, 'Rendering'),
                            error: (error) =>
                                createElement('p', null, String(error)),
                            onError: (error) => void reported.push(error),
                        }),
                    ),
                )
                await act(() => Bun.sleep(5))
            }
            const first = new Error('No font')
            await show(document({ title: 'First' }))
            expect(container.textContent).toBe('Rendering')
            await act(async () => renders[0]?.reject(first))
            expect(container.textContent).toBe('Error: No font')
            expect(reported).toEqual([first])

            // It stays while the next document renders, unlike the fallback
            // of a document that is gone.
            await show(document({ title: 'Second' }))
            expect(container.textContent).toBe('Error: No font')
            await show(null)
            expect(container.textContent).toBe('Rendering')

            await show(document({ title: 'Third' }))
            // The render of a document that is gone reports nothing.
            await act(async () => renders[1]?.reject(new Error('Too late')))
            await act(async () => renders[2]?.resolve(pdf))
            const frame = container.children[0]
            expect(frame?.tagName).toBe('IFRAME')
            expect(container.textContent).toBe('')

            const later = new Error('No image')
            await show(document({ title: 'Fourth' }))
            await act(async () => renders[3]?.reject(later))
            expect(container.children).toEqual([frame!])
            expect(reported).toEqual([first, later])
        })
    },
)

clientTest('PdfPreview takes a node as its error', async () => {
    const { engine, renders } = pendingEngine()
    await withReactRoot(async (root, container) => {
        function show(error?: string) {
            return act(() =>
                root.render(
                    createElement(PdfPreview, {
                        document: document({ title: 'Broken' }),
                        engine,
                        debounceMs: 0,
                        fallback: 'Rendering',
                        error,
                    }),
                ),
            )
        }
        await show()
        await act(() => Bun.sleep(5))
        await act(async () => renders[0]?.reject(new Error('No font')))
        // Without an error of its own, the fallback stays.
        expect(container.textContent).toBe('Rendering')
        await show('Please try again')
        expect(container.textContent).toBe('Please try again')
        // An empty one shows nothing.
        await show('')
        expect(container.textContent).toBe('')
        expect(renders).toHaveLength(1)
    })
})

clientTest(
    'mounted PdfPreview keeps its iframe until a new PDF commits',
    async () => {
        const { engine, renders: pending } = pendingEngine()
        let finalUrl = ''
        await withReactRoot(async (root, container) => {
            function show(input: RenderInput | null) {
                return act(() =>
                    root.render(
                        createElement(PdfPreview, {
                            document: input,
                            engine,
                            debounceMs: 0,
                            fallback: createElement('p', null, 'No PDF'),
                            title: 'Invoice',
                        }),
                    ),
                )
            }

            await show(null)
            expect(container.children[0]?.textContent).toBe('No PDF')
            await show(document({ title: 'First' }))
            await act(() => Bun.sleep(5))
            await act(async () => pending[0]?.resolve(pdf))
            expect(pending).toHaveLength(1)
            const firstFrame = container.children[0]
            const firstUrl = firstFrame?.getAttribute('src') ?? ''
            expect(firstFrame?.tagName).toBe('IFRAME')
            expect(firstFrame?.getAttribute('title')).toBe('Invoice')
            expect(resolveObjectURL(firstUrl)).toBeInstanceOf(Blob)

            await show(document({ title: 'Failed' }))
            await act(() => Bun.sleep(5))
            await act(async () =>
                pending[1]?.reject(new Error('Preview failed')),
            )
            expect(container.children[0]).toBe(firstFrame)
            expect(resolveObjectURL(firstUrl)).toBeInstanceOf(Blob)

            await show(document({ title: 'Replacement' }))
            await act(() => Bun.sleep(5))
            expect(container.children[0]).toBe(firstFrame)
            expect(resolveObjectURL(firstUrl)).toBeInstanceOf(Blob)
            const installed: string[] = []
            const append = container.appendChild.bind(container)
            const appendChild = spyOn(
                container,
                'appendChild',
            ).mockImplementation((child) => {
                installed.push(child.tagName)
                if (child.tagName === 'IFRAME') {
                    expect(resolveObjectURL(firstUrl)).toBeInstanceOf(Blob)
                    expect(
                        resolveObjectURL(child.getAttribute('src') ?? ''),
                    ).toBeInstanceOf(Blob)
                }
                append(child)
            })
            try {
                await act(async () => pending[2]?.resolve(pdf))
            } finally {
                appendChild.mockRestore()
            }
            expect(installed).toEqual(['IFRAME'])
            const secondFrame = container.children[0]
            const secondUrl = secondFrame?.getAttribute('src') ?? ''
            expect(secondFrame).not.toBe(firstFrame)
            expect(secondUrl).not.toBe(firstUrl)
            expect(resolveObjectURL(firstUrl)).toBeUndefined()
            expect(resolveObjectURL(secondUrl)).toBeInstanceOf(Blob)

            await show(null)
            expect(container.children[0]?.textContent).toBe('No PDF')
            expect(resolveObjectURL(secondUrl)).toBeUndefined()

            await show(document({ title: 'Final' }))
            await act(() => Bun.sleep(5))
            await act(async () => pending[3]?.resolve(pdf))
            finalUrl = container.children[0]?.getAttribute('src') ?? ''
            expect(resolveObjectURL(finalUrl)).toBeInstanceOf(Blob)
        })
        expect(resolveObjectURL(finalUrl)).toBeUndefined()
    },
)
