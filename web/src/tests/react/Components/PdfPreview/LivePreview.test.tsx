/** @jsxImportSource react */
import { afterAll, beforeAll, expect, spyOn, test } from 'bun:test'
import * as React from 'react'
import {
    createEngine,
    document,
    formField,
    page,
    previewResponse,
    text,
    view,
    type DocumentInput,
    type Engine,
} from '../../../../index.ts'
import type { PreviewRenderOptions } from '../../../../preview/Types/session.types.ts'
import {
    PdfPreview,
    type PdfLivePreviewProps,
    type PdfPreviewElement,
} from '../../../../react.ts'
import { fixture } from '../../../fixtures.ts'
import { installFakeCanvas } from '../../../preview/fake-canvas.ts'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'
import { markedGerman, unmarkedTexts } from '../../marked-language.ts'
import { withPageDocument } from '../../page-document.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

let engine: Engine
let removeFakeCanvas: () => void
beforeAll(async () => {
    removeFakeCanvas = installFakeCanvas()
    engine = await createEngine()
})
afterAll(() => removeFakeCanvas())

interface Form {
    readonly lines: readonly string[]
    readonly paid?: boolean
    readonly due?: Date
}

/** One element per line, a checkbox in front of the page and two choices. */
function formDocument({ lines, paid = false }: Form): DocumentInput {
    return document(
        {
            title: 'Form',
            formFields: [
                {
                    type: 'checkbox',
                    name: 'paid',
                    label: 'Paid',
                    page: 1,
                    rect: { x: 400, y: 50, width: 12, height: 12 },
                    checked: paid,
                },
            ],
        },
        [
            page({ size: 'A4' }, [
                view(
                    {},
                    lines.map((line, index) =>
                        text(
                            { id: `line-${index + 1}`, dataset: { line } },
                            line,
                        ),
                    ),
                ),
                ...[true, false].map((isTransfer) =>
                    formField({
                        type: 'radio',
                        name: 'method',
                        label: isTransfer ? 'Transfer' : 'Card',
                        value: isTransfer ? 'transfer' : 'card',
                        checked: isTransfer !== paid,
                    }),
                ),
            ]),
        ],
    )
}

function renderForm(form: Form, options: PreviewRenderOptions) {
    return engine.renderPreview(formDocument(form), options)
}

interface Preview extends ReturnType<typeof screenOf> {
    readonly container: HostElement
    readonly errors: readonly unknown[]
    readonly elements: readonly PdfPreviewElement[]
    readonly update: (
        props: Partial<PdfLivePreviewProps<Form>>,
    ) => Promise<void>
}

async function withPreview(
    props: Partial<PdfLivePreviewProps<Form>>,
    run: (preview: Preview) => Promise<void>,
): Promise<void> {
    const errors: unknown[] = []
    const elements: PdfPreviewElement[] = []
    await withReactRoot(async (root, container) => {
        let current = props
        async function update(changes: Partial<PdfLivePreviewProps<Form>>) {
            current = { ...current, ...changes }
            await React.act(async () =>
                root.render(
                    <PdfPreview<Form>
                        input={{ lines: ['One', 'Two', 'Three'] }}
                        render={renderForm}
                        onError={(error) => void errors.push(error)}
                        onElementClick={(element) =>
                            void elements.push(element)
                        }
                        fallback={<p>Rendering …</p>}
                        {...current}
                    />,
                ),
            )
        }
        await update({})
        const screen = screenOf(container)
        await run({ ...screen, container, errors, elements, update })
    })
}

function isShown({ all }: Preview) {
    return all('Elements on page 1').length > 0
}
function pixels(value: unknown) {
    return Number.parseFloat(String(value))
}
function named(root: HostElement, tag: string) {
    return root.findAll(({ tagName }) => tagName === tag)
}

clientTest('shows the fallback, then the pages of the input', async () => {
    // The first render waits, or it can be done before the fallback is read.
    const checked = Promise.withResolvers<void>()
    async function render(form: Form, options: PreviewRenderOptions) {
        await checked.promise
        return renderForm(form, options)
    }
    await withPreview({ render }, async (preview) => {
        const { container, get, all, errors, until } = preview
        expect(container.textContent).toBe('Rendering …')
        checked.resolve()
        await until(() => isShown(preview))
        expect(get('PDF preview').getAttribute('data-pdf-theme')).toBe('auto')
        expect(container.textContent).toContain('OneTwoThree')
        expect(get('Page 1').drawing.take()).toEqual(['drawCanvas'])
        expect(get('Page 1').frames).toEqual([])
        // The toolbar and the sidebar are there for those who ask for them.
        expect(all('PDF toolbar')).toEqual([])
        expect(errors).toEqual([])
    })
})

clientTest('uses the texts of the language of the viewer', async () => {
    await withPreview(
        { language: markedGerman, toolbar: true, sidebar: 'thumbnails' },
        async ({ container, all, get, until, update }) => {
            await until(() => all('⟦Elemente auf Seite 1⟧').length > 0)
            await until(() => all('⟦PDF-Symbolleiste⟧').length > 0)
            await until(() => all('⟦PDF-Seitenleiste⟧').length > 0)
            const root = get('⟦PDF-Vorschau⟧')
            expect(root.getAttribute('lang')).toBe('de')
            // The names of the elements and fields are texts of the document.
            expect(new Set(unmarkedTexts(container))).toEqual(
                new Set(['One', 'Two', 'Three', 'Paid', 'Transfer', 'Card']),
            )
            await update({ language: undefined })
            expect(get('PDF preview').getAttribute('lang')).toBeUndefined()
        },
    )
})

clientTest('follows the content of the input, not its identity', async () => {
    const inputs: string[] = []
    function render(form: Form, options: PreviewRenderOptions) {
        inputs.push(form.lines.join())
        return renderForm(form, options)
    }
    await withPreview(
        { input: { lines: ['One'] }, render },
        async (preview) => {
            const { container, get, update, until } = preview
            await until(() => isShown(preview))
            get('Page 1').drawing.take()
            await update({ input: { lines: ['One'] } })
            expect(inputs).toEqual(['One'])

            await update({ input: { lines: ['One', 'Two'] } })
            await until(() => container.textContent.includes('Two'))
            expect(inputs).toEqual(['One', 'One,Two'])
            // The canvas stays and gets the new line only.
            expect(get('Page 1').drawing.take()).not.toEqual([])
            expect(get('Two').tagName).toBe('BUTTON')
        },
    )
})

clientTest('a click reports the element below the pointer', async () => {
    await withPreview({}, async (preview) => {
        const { get, elements, update, until } = preview
        await until(() => isShown(preview))
        const group = get('Elements on page 1')
        const sheet = group.parentNode!
        const second = get('Two').style
        const x = pixels(second.left) + 1
        const y = pixels(second.top) + 1
        const at = { clientX: x, clientY: y }
        const below = { clientX: x, clientY: 700 }

        await fire(sheet, 'pointermove', at)
        expect(sheet.style.cursor).toBe('pointer')
        await fire(sheet, 'pointermove', below)
        expect(sheet.style.cursor).toBe('')
        await fire(sheet, 'click', below)
        expect(elements).toEqual([])

        await fire(sheet, 'click', at)
        expect(elements).toMatchObject([
            { id: 'line-2', dataset: { line: 'Two' }, page: 0 },
        ])
        // The end of a selection is no click, and a link keeps its own.
        Object.assign(globalThis, {
            getSelection: () => ({ isCollapsed: false }),
        })
        try {
            await fire(sheet, 'click', at)
        } finally {
            Reflect.deleteProperty(globalThis, 'getSelection')
        }
        await fire(get('Two'), 'click', at)
        expect(elements.map(({ id }) => id)).toEqual(['line-2', 'line-2'])

        await update({ onElementClick: undefined })
        expect(get('Elements on page 1').getAttribute('hidden')).toBe('')
        await fire(sheet, 'click', at)
        expect(elements).toHaveLength(2)
        expect(sheet.style.cursor).toBe('')
    })
})

clientTest('a turned page finds the same elements', async () => {
    await withPreview(
        { toolbar: true, input: { lines: ['One', 'Two'] } },
        async (preview) => {
            const { get, all, elements, until } = preview
            await until(() => isShown(preview))
            await until(() => all('PDF toolbar').length > 0)
            await fire(get('Rotate clockwise'), 'click')
            const sheet = get('Elements on page 1').parentNode!
            const style = get('Two').style
            const width = pixels(sheet.style.width)
            const height = pixels(sheet.style.height)
            // A quarter turn around the center of the page.
            const x = pixels(style.left) + 1 - width / 2
            const y = pixels(style.top) + 1 - height / 2
            await fire(sheet, 'click', {
                clientX: width / 2 - y,
                clientY: height / 2 + x,
            })
            expect(elements.map(({ id }) => id)).toEqual(['line-2'])
        },
    )
})

clientTest('the keyboard reaches every element', async () => {
    await withPreview({}, async (preview) => {
        const { container, get, elements, until } = preview
        await until(() => isShown(preview))
        function focused() {
            return container.ownerDocument.activeElement?.getAttribute(
                'aria-label',
            )
        }
        async function press(key: string, more = {}) {
            return fire(get('Elements on page 1'), 'keydown', { key, ...more })
        }
        function reachable() {
            return get('Elements on page 1')
                .children.filter(
                    (element) => element.getAttribute('tabindex') === '0',
                )
                .map((element) => element.getAttribute('aria-label'))
        }

        expect(reachable()).toEqual(['One'])
        const down = await press('ArrowDown')
        expect(down.defaultPrevented).toBe(true)
        expect(focused()).toBe('Two')
        await press('End')
        expect(focused()).toBe('Three')
        await press('ArrowRight')
        expect(focused()).toBe('Three')
        await press('ArrowUp')
        await press('ArrowLeft')
        await press('ArrowLeft')
        expect(focused()).toBe('One')
        expect((await press('x')).defaultPrevented).toBe(false)
        const moved = await press('End', { ctrlKey: true })
        expect(moved.defaultPrevented).toBe(false)

        await fire(get('Three'), 'focusin')
        expect(reachable()).toEqual(['Three'])
        await press('Home')
        expect(reachable()).toEqual(['One'])
        await fire(get('One'), 'click')
        expect(elements).toMatchObject([{ id: 'line-1' }])
    })
})

clientTest('screen readers hear the state of a choice', async () => {
    await withPreview(
        { input: { lines: ['One'], paid: true } },
        async (preview) => {
            const { get, update, until } = preview
            await until(() => isShown(preview))
            function checked() {
                return ['Paid', 'Transfer', 'Card'].map((name) =>
                    get(name).getAttribute('aria-checked'),
                )
            }
            expect(checked()).toEqual(['true', 'false', 'true'])
            expect(get('Paid').getAttribute('aria-readonly')).toBe('true')
            expect(get('Paid').getAttribute('role')).toBe('checkbox')
            expect(get('Card').getAttribute('role')).toBe('radio')
            await update({ input: { lines: ['One'], paid: false } })
            await until(() => checked()[0] === 'false')
            expect(checked()).toEqual(['false', 'true', 'false'])
        },
    )
})

clientTest('a failed render keeps the last pages', async () => {
    const failure = new Error('The server is away')
    async function render(form: Form, options: PreviewRenderOptions) {
        if (form.lines[0] === 'Fail') throw failure
        return renderForm(form, options)
    }
    await withPreview({ render }, async (preview) => {
        const { container, errors, update, until } = preview
        await until(() => isShown(preview))
        await update({ input: { lines: ['Fail'] } })
        await until(() => errors.length > 0)
        expect(errors).toEqual([failure])
        expect(container.textContent).toContain('OneTwoThree')
        await update({ input: { lines: ['Again'] } })
        await until(() => container.textContent.includes('Again'))
        expect(errors).toHaveLength(1)
    })
})

clientTest('an error replaces the fallback until there are pages', async () => {
    const failure = new Error('The server is away')
    async function render(form: Form, options: PreviewRenderOptions) {
        if (form.lines[0] === 'Fail') throw failure
        return renderForm(form, options)
    }
    const input = { lines: ['Fail'] }
    await withPreview({ input, render }, async (preview) => {
        const { container, errors, update, until } = preview
        await until(() => errors.length > 0)
        // Without an error of its own, the fallback stays.
        expect(container.textContent).toBe('Rendering …')
        await update({ error: <p>Please try again</p> })
        expect(container.textContent).toBe('Please try again')
        await update({ error: (error) => <p>{String(error)}</p> })
        expect(container.textContent).toBe(String(failure))

        await update({ input: { lines: ['Again'] } })
        await until(() => isShown(preview))
        expect(container.textContent).not.toContain(String(failure))
        await update({ input })
        await until(() => errors.length > 1)
        expect(container.textContent).toContain('Again')
        expect(container.textContent).not.toContain(String(failure))
        expect(errors).toEqual([failure, failure])
    })
})

/** Answers requests as routes do, and remembers their URLs and inputs. */
/** The answers of routes that refuse their request. */
const refusals: Readonly<Record<string, () => Response>> = {
    '/api/missing': () => new Response(null, { status: 404 }),
    '/api/refused': () =>
        // Over HTTP a server sets this type for text; `Response` of Bun does not.
        new Response(`customer is missing${'.'.repeat(1000)}`, {
            status: 400,
            headers: { 'content-type': 'text/plain;charset=UTF-8' },
        }),
    '/api/failed': () => new Response('at query.ts:12', { status: 500 }),
    '/api/page': () =>
        new Response('<h1>Not found</h1>', {
            status: 404,
            headers: { 'content-type': 'text/html' },
        }),
}

function serveRoutes() {
    const requests: { url: string; input: unknown }[] = []
    const fetchFile = globalThis.fetch
    const fetched = spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            (target: string | URL | Request, init?: RequestInit) => {
                const url = target as string
                if (url.startsWith('blob:')) return fetchFile(url)
                return previewResponse(
                    new Request(`http://localhost${url}`, init),
                    (input) => {
                        requests.push({ url, input })
                        return refusals[url]?.() ?? formDocument(input as Form)
                    },
                    { engine },
                )
            },
            { preconnect: fetch.preconnect },
        ),
    )
    return { requests, [Symbol.dispose]: () => fetched.mockRestore() }
}

clientTest('a URL as render posts the input to its route', async () => {
    using routes = serveRoutes()
    const input = { lines: ['One', 'Two'], due: new Date(0) }
    await withPreview({ input, render: '/api/form' }, async (preview) => {
        const { container, errors, until, update } = preview
        await until(() => isShown(preview))
        expect(container.textContent).toContain('OneTwo')
        const sent = { ...input, due: '1970-01-01T00:00:00.000Z' }
        expect(routes.requests).toEqual([{ url: '/api/form', input: sent }])

        // The same content does not render again, another route does.
        await update({ input: { ...input, due: new Date(0) } })
        await update({ render: '/api/missing' })
        await until(() => errors.length > 0)
        expect(errors).toEqual([
            new Error('the preview request failed (HTTP 404)'),
        ])
        expect(container.textContent).toContain('OneTwo')
        await update({ render: '/api/other' })
        await until(() => routes.requests.length === 3)
        expect(routes.requests.map(({ url }) => url)).toEqual([
            '/api/form',
            '/api/missing',
            '/api/other',
        ])

        // So does a change from a route to a function.
        await update({
            render: (_form, options) =>
                renderForm({ lines: ['Local'] }, options),
        })
        await until(() => container.textContent.includes('Local'))
        expect(errors).toHaveLength(1)
        expect(routes.requests).toHaveLength(3)
    })
})

clientTest.each([
    ['/api/refused', `(HTTP 400): ${'customer is missing'.padEnd(500, '.')}`],
    ['/api/failed', '(HTTP 500)'],
    ['/api/page', '(HTTP 404)'],
])('an error has the reason that %s gives', async (render, reason) => {
    using routes = serveRoutes()
    await withPreview(
        { input: { lines: ['One'] }, render },
        async (preview) => {
            await preview.until(() => preview.errors.length > 0)
            expect(preview.errors[0]).toEqual(
                new Error(`the preview request failed ${reason}`),
            )
            expect(routes.requests).not.toHaveLength(0)
        },
    )
})

clientTest('another URL does not wait for the first one', async () => {
    const signals: AbortSignal[] = []
    const fetched = spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            (_target: string | URL | Request, init?: RequestInit) => {
                signals.push(init!.signal!)
                return new Promise<never>(() => undefined)
            },
            { preconnect: fetch.preconnect },
        ),
    )
    await withPreview({ render: '/api/silent' }, async (preview) => {
        await preview.until(() => signals.length === 1)
        fetched.mockRestore()
        using routes = serveRoutes()
        await preview.update({ render: '/api/form' })
        await preview.until(() => isShown(preview))
        expect(routes.requests).toHaveLength(1)
        expect(signals[0]!.aborted).toBeTrue()
    })
})

clientTest('a URL never gets the input that a function rendered', async () => {
    using routes = serveRoutes()
    const inputs: Form[] = []
    function render(form: Form, options: PreviewRenderOptions) {
        inputs.push(form)
        return renderForm(form, options)
    }
    const local = { lines: ['Local'] }
    const props = { input: local, render, toolbar: true }
    await withPreview(props, async (preview) => {
        const { all, errors, get, until, update } = preview
        await until(() => isShown(preview))
        await until(() => all('Download PDF').length > 0)
        const sent = { lines: ['Sent'] }
        await update({ input: sent, render: '/api/missing' })
        await until(() => errors.length > 0)
        // The pages of the function are still there, and so is their PDF.
        await withPageDocument(async ({ downloads }) => {
            await fire(get('Download PDF'), 'click')
            await until(() => downloads.length > 0)
        })
        expect(inputs).toEqual([local, local])
        expect(routes.requests).toEqual([{ url: '/api/missing', input: sent }])
    })
})

clientTest('shows the PDF of an engine without a preview', async () => {
    const pdf = fixture('pdf/letterhead.pdf')
    // Also has the late downloads of other tests.
    const revoked: string[] = []
    const shown: string[] = []
    const revoke = spyOn(URL, 'revokeObjectURL').mockImplementation(
        (url) => void revoked.push(url),
    )
    try {
        await withPreview(
            { render: () => pdf.slice(), title: 'Offer', className: 'frame' },
            async ({ container, until, update }) => {
                function frames() {
                    return named(container, 'IFRAME')
                }
                await until(() => frames().length > 0)
                const frame = frames()[0]!
                expect(frame.getAttribute('title')).toBe('Offer')
                const url = frame.getAttribute('src')!
                shown.push(url)
                expect(url).toStartWith('blob:')
                expect(frame.getAttribute('class')).toBe('frame')
                expect(await (await fetch(url)).bytes()).toEqual(pdf)
                // The next answer waits for a pause and gets a fresh frame.
                await update({ input: { lines: ['Other'] } })
                await until(() => revoked.includes(url))
                const next = frames()[0]!.getAttribute('src')!
                shown.push(next)
                expect(next).not.toBe(url)
                expect(revoked).not.toContain(next)
            },
        )
        expect(revoked).toEqual(expect.arrayContaining(shown))
    } finally {
        revoke.mockRestore()
    }
})
