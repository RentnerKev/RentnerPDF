import { expect, spyOn, test } from 'bun:test'
import * as React from 'react'
import { flushSync } from 'react-dom'
import { renderToStaticMarkup, renderToString } from 'react-dom/server'
import type { RenderInput } from '../../../../engine/Types/engine.types.ts'
import type { RenderOptions } from '../../../../engine/Types/render-options.types.ts'
import type { RenderResult } from '../../../../engine/Types/render-result.types.ts'
import { document } from '../../../../ir/factories.ts'
import { PdfDownload } from '../../../../react/Components/PdfDownload/PdfDownload.ts'
import type { PdfDownloadProps } from '../../../../react/Components/PdfDownload/Types/pdf-download.types.ts'
import type { PdfRenderer } from '../../../../react/Types/preview.types.ts'
import { eventually } from '../../../engine/batch-documents.ts'
import { replaceWorker } from '../../../worker/fake-worker.ts'
import { fire, withReactRoot, type HostElement } from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'

const {
    Activity,
    Fragment,
    StrictMode,
    act,
    createElement,
    isValidElement,
    useId,
} = React

const bytes = new TextEncoder().encode('%PDF-download')
const pdf: RenderResult = {
    pdf: bytes,
    pageCount: 1,
    warnings: [],
    diagnostics: [],
    imageDiagnostics: [],
}
const invoice = document({ title: 'Invoice' })

// React exposes act() in its development build.
const production = process.env.NODE_ENV === 'production'
const clientTest = test.skipIf(production)
const activityTest = test.skipIf(production || Activity === undefined)

interface StartedRender {
    readonly input: RenderInput
    readonly signal: AbortSignal | undefined
    readonly completion: ReturnType<typeof Promise.withResolvers<RenderResult>>
}

/** An engine whose renders end when the test says so. */
function heldEngine() {
    const renders: StartedRender[] = []
    const engine: PdfRenderer = {
        renderDetailed(input: RenderInput, options?: RenderOptions) {
            const completion = Promise.withResolvers<RenderResult>()
            renders.push({ input, signal: options?.signal, completion })
            return completion.promise
        },
    }
    return { engine, renders }
}

function unusedEngine(): never {
    throw new Error('Nothing renders before a click')
}

function buttonIn(container: HostElement): HostElement {
    const [button] = container.findAll(
        (element) => element.tagName === 'BUTTON',
    )
    if (button === undefined) throw new Error('No button')
    return button
}

/** What the button shows and tells assistive technology. */
function stateOf(button: HostElement) {
    return {
        text: button.textContent,
        busy: button.getAttribute('aria-busy'),
        blocked: button.getAttribute('aria-disabled'),
    }
}

const ready = { text: 'Download', busy: undefined, blocked: undefined }

/** Content of a button with an ID that depends on its position. */
function Label() {
    return createElement('span', { id: useId() }, 'Download')
}

/** The markup of a button with that content. */
function labelMarkup() {
    return renderToString(
        createElement(PdfDownload, { document: invoice }, createElement(Label)),
    )
}

/** Mounts the button on a page that takes downloads. */
async function withDownload(
    props: PdfDownloadProps,
    run: (screen: {
        readonly container: HostElement
        readonly downloads: readonly {
            readonly name: string
            readonly file: Promise<Uint8Array>
        }[]
        readonly refuse: (error: Error) => void
        readonly show: (props: PdfDownloadProps) => Promise<void>
        readonly unmount: () => Promise<void>
        readonly click: () => Promise<Event>
    }) => Promise<void>,
): Promise<void> {
    await withPageDocument(async ({ downloads, refuse }) => {
        await withReactRoot(async (root, container) => {
            async function show(next: PdfDownloadProps) {
                await act(() =>
                    root.render(
                        createElement(
                            StrictMode,
                            null,
                            createElement(PdfDownload, next, 'Download'),
                        ),
                    ),
                )
            }
            await show(props)
            await run({
                container,
                downloads,
                refuse,
                show,
                unmount: async () => act(() => root.render(null)),
                click: () => fire(buttonIn(container), 'click'),
            })
        })
    })
}

test('a server renders the button without calling an engine', () => {
    const markup = renderToStaticMarkup(
        createElement(
            PdfDownload,
            {
                document: invoice,
                fileName: 'invoice.pdf',
                engine: unusedEngine,
                fallback: 'Rendering …',
                error: 'Failed',
                className: 'primary',
            },
            'Download',
        ),
    )
    expect(markup).toBe(
        '<button class="primary" type="button">Download</button>',
    )
})

test('a server calls no hooks, which another React could not run', () => {
    let node: unknown = PdfDownload({ document: invoice, children: 'Download' })
    // Outside of a render, every hook throws.
    while (isValidElement<object>(node) && typeof node.type === 'function')
        node = (node.type as (props: object) => unknown)(node.props)
    expect(node).toMatchObject({
        type: Fragment,
        props: {
            children: [
                {
                    type: 'button',
                    props: { type: 'button', children: 'Download' },
                },
                false,
            ],
        },
    })
})

test('the content gets the same IDs on a server and in the browser', async () => {
    const server = labelMarkup()
    expect(server).toContain('<span id="_R_')
    // With a window, it renders what the browser hydrates the markup with.
    await withReactRoot(async () => {
        expect(labelMarkup()).toBe(server)
    })
})

test('without a document the button is disabled', () => {
    for (const input of [null, undefined])
        expect(
            renderToStaticMarkup(
                createElement(PdfDownload, { document: input }, 'Download'),
            ),
        ).toBe('<button type="button" disabled="">Download</button>')
})

clientTest('a click renders the document and downloads it', async () => {
    const { engine, renders } = heldEngine()
    const props = {
        document: invoice,
        fileName: 'invoice-7.pdf',
        engine,
        fallback: 'Rendering …',
        className: 'primary',
        title: 'As a PDF',
    }
    await withDownload(props, async ({ container, downloads, click }) => {
        const button = buttonIn(container)
        expect(button.getAttribute('class')).toBe('primary')
        expect(button.getAttribute('title')).toBe('As a PDF')
        expect(stateOf(button)).toEqual(ready)
        expect(renders).toEqual([])

        await click()
        expect(renders.map(({ input }) => input)).toEqual([invoice])
        expect(stateOf(button)).toEqual({
            text: 'Rendering …',
            busy: 'true',
            blocked: 'true',
        })
        // `disabled` would take the focus from the button.
        expect(button.getAttribute('disabled')).toBeUndefined()
        expect(downloads).toEqual([])

        await act(async () => renders[0]?.completion.resolve(pdf))
        expect(downloads.map(({ name }) => name)).toEqual(['invoice-7.pdf'])
        expect(await downloads[0]?.file).toEqual(bytes)
        expect(stateOf(button)).toEqual(ready)
    })
})

clientTest('further clicks wait until the PDF is there', async () => {
    const { engine, renders } = heldEngine()
    let clicks = 0
    const props = { document: invoice, engine, onClick: () => clicks++ }
    await withDownload(props, async ({ container, downloads, click }) => {
        await click()
        // Without a fallback, the content stays.
        expect(stateOf(buttonIn(container))).toMatchObject({
            text: 'Download',
            busy: 'true',
        })
        await click()
        await click()
        expect([clicks, renders.length]).toEqual([1, 1])

        await act(async () => renders[0]?.completion.resolve(pdf))
        await click()
        expect([clicks, renders.length]).toEqual([2, 2])
        await act(async () => renders[1]?.completion.resolve(pdf))
        expect(downloads.map(({ name }) => name)).toEqual([
            'document.pdf',
            'document.pdf',
        ])
    })
})

clientTest('a click takes the document of the latest render', async () => {
    const { engine, renders } = heldEngine()
    const later = document({ title: 'Later' })
    await withDownload(
        { document: invoice, engine },
        async ({ show, click, downloads }) => {
            await show({ document: later, fileName: 'later', engine })
            await click()
            // What changes during the render is for the next click.
            await show({ document: invoice, fileName: 'next', engine })
            await act(async () => renders[0]?.completion.resolve(pdf))
            expect(renders.map(({ input }) => input)).toEqual([later])
            expect(downloads.map(({ name }) => name)).toEqual(['later.pdf'])
        },
    )
})

clientTest('onClick can keep the download from starting', async () => {
    const { engine, renders } = heldEngine()
    const props: PdfDownloadProps = {
        document: invoice,
        engine,
        onClick: (event) => event.preventDefault(),
    }
    await withDownload(props, async ({ container, click }) => {
        await click()
        expect(renders).toEqual([])
        expect(stateOf(buttonIn(container))).toEqual(ready)
    })
})

clientTest('shows an error next to the button until the next try', async () => {
    const { engine, renders } = heldEngine()
    const props: PdfDownloadProps = {
        document: invoice,
        engine,
        error: (error) => createElement('p', null, String(error)),
    }
    await withDownload(props, async (screen) => {
        const { container, downloads, click, show } = screen
        await click()
        await act(async () =>
            renders[0]?.completion.reject(new Error('No glyph')),
        )
        expect(container.children.map(({ tagName }) => tagName)).toEqual([
            'BUTTON',
            'P',
        ])
        expect(container.textContent).toBe('DownloadError: No glyph')
        expect(stateOf(buttonIn(container))).toEqual(ready)

        await show({ ...props, error: 'Please try again' })
        expect(container.textContent).toBe('DownloadPlease try again')

        await click()
        expect(container.textContent).toBe('Download')
        await act(async () => renders[1]?.completion.resolve(pdf))
        expect(container.textContent).toBe('Download')
        expect(downloads).toHaveLength(1)
    })
})

clientTest('shows why an engine or the browser failed', async () => {
    const { engine, renders } = heldEngine()
    const error = String
    await withDownload(
        { document: invoice, engine: () => Promise.reject('No engine'), error },
        async ({ container, click, show, refuse }) => {
            await click()
            expect(container.textContent).toBe('DownloadNo engine')

            await show({ document: invoice, engine, error })
            await click()
            refuse(new Error('Blocked'))
            await act(async () => renders[0]?.completion.resolve(pdf))
            expect(container.textContent).toBe('DownloadError: Blocked')
        },
    )
})

clientTest('an error without a place to show goes to the console', async () => {
    const { engine, renders } = heldEngine()
    const log = spyOn(console, 'error').mockImplementation(() => {})
    try {
        await withDownload(
            { document: invoice, engine },
            async ({ container, click }) => {
                const error = new Error('No glyph')
                await click()
                await act(async () => renders[0]?.completion.reject(error))
                expect(log.mock.calls).toEqual([[error]])
                expect(container.textContent).toBe('Download')
            },
        )
    } finally {
        log.mockRestore()
    }
})

clientTest('leaving the page cancels the render', async () => {
    const { engine, renders } = heldEngine()
    await withDownload(
        { document: invoice, engine },
        async ({ click, unmount, downloads }) => {
            await click()
            expect(renders[0]?.signal?.aborted).toBe(false)
            await unmount()
            expect(renders[0]?.signal?.aborted).toBe(true)
            await act(async () => renders[0]?.completion.resolve(pdf))
            expect(downloads).toEqual([])
        },
    )
})

clientTest('leaving the page before the engine is there', async () => {
    const { engine, renders } = heldEngine()
    const starting = Promise.withResolvers<PdfRenderer>()
    await withDownload(
        { document: invoice, engine: () => starting.promise },
        async ({ click, unmount }) => {
            await click()
            await unmount()
            await act(async () => starting.resolve(engine))
            expect(renders).toEqual([])
        },
    )
})

clientTest('nothing starts when onClick removes the button', async () => {
    const { engine, renders } = heldEngine()
    await withReactRoot(async (root, container) => {
        await act(() =>
            root.render(
                createElement(
                    PdfDownload,
                    {
                        document: invoice,
                        engine,
                        onClick: () => flushSync(() => root.render(null)),
                    },
                    'Download',
                ),
            ),
        )
        await fire(buttonIn(container), 'click')
        expect(container.childNodes).toEqual([])
        expect(renders).toEqual([])
    })
})

activityTest('a hidden button works again when it is back', async () => {
    const { engine, renders } = heldEngine()
    await withPageDocument(async ({ downloads }) => {
        await withReactRoot(async (root, container) => {
            function show(mode: 'visible' | 'hidden') {
                return act(() =>
                    root.render(
                        createElement(Activity, {
                            mode,
                            children: createElement(
                                PdfDownload,
                                { document: invoice, engine },
                                'Download',
                            ),
                        }),
                    ),
                )
            }
            await show('visible')
            await fire(buttonIn(container), 'click')
            await show('hidden')
            expect(renders[0]?.signal?.aborted).toBe(true)
            await show('visible')
            expect(stateOf(buttonIn(container))).toEqual(ready)
            await fire(buttonIn(container), 'click')
            await act(async () => renders[1]?.completion.resolve(pdf))
            expect(downloads).toHaveLength(1)
        })
    })
})

clientTest('starts the engine of the page with the first click', async () => {
    const fake = replaceWorker()
    try {
        await withDownload(
            { document: invoice },
            async ({ click, downloads }) => {
                expect(fake.started).toEqual([])
                await click()
                await act(async () => {
                    await eventually(() => fake.started.length === 1, 5000)
                    const [worker] = fake.started
                    worker?.ready()
                    await eventually(
                        () =>
                            worker?.posted.some(
                                ({ type }) => type === 'render',
                            ) ?? false,
                        5000,
                    )
                    worker?.rendered(bytes)
                    await eventually(() => downloads.length === 1, 5000)
                })
                expect(await downloads[0]?.file).toEqual(bytes)
            },
        )
    } finally {
        // The module keeps the engine of the page until it breaks.
        fake.started[0]?.fail('the test is over')
        await Bun.sleep(0)
        fake.restore()
    }
})
