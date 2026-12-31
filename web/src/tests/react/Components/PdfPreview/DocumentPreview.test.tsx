/** @jsxImportSource react */
// `<PdfPreview document>`: the page renders the document itself and shows it
// like the pages of a server.
import { afterAll, beforeAll, expect, spyOn, test } from 'bun:test'
import * as React from 'react'
import type { ReactNode } from 'react'
import {
    createEngine,
    document,
    type Engine,
    page,
    text,
} from '../../../../index.ts'
import {
    Document,
    Page,
    PdfPreview,
    type PdfPreviewElement,
    type PdfPreviewProps,
    type PdfPreviewRenderer,
    renderToPdf,
    Text,
} from '../../../../react.ts'
import { installFakeCanvas } from '../../../preview/fake-canvas.ts'
import { same } from '../../../same-bytes.ts'
import {
    fire,
    type HostElement,
    screenOf,
    withReactRoot,
} from '../../client-root.ts'
import { withPageDocument } from '../../page-document.ts'

// Only the development build of React has act(), so it is no import by name.
const { act } = React
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

let engine: Engine
let removeFakeCanvas: () => void
beforeAll(async () => {
    removeFakeCanvas = installFakeCanvas()
    engine = await createEngine()
})
afterAll(() => removeFakeCanvas())

function Letter({ lines }: { readonly lines: readonly string[] }) {
    if (lines[0] === 'Fail') throw new Error('no such customer')
    return (
        <Document title="Letter" creationDate="2026-01-02T03:04:05Z">
            <Page>
                {lines.map((line, index) => (
                    <Text key={line} id={`line-${index + 1}`}>
                        {line}
                    </Text>
                ))}
            </Page>
        </Document>
    )
}

/** The same without React components. */
function letter(line: string) {
    return document({}, [page({}, [text(line)])])
}

interface Preview extends ReturnType<typeof screenOf> {
    readonly container: HostElement
    readonly update: (props: Partial<PdfPreviewProps>) => Promise<void>
}

async function withPreview(
    props: Partial<PdfPreviewProps>,
    run: (preview: Preview) => Promise<void>,
): Promise<void> {
    await withReactRoot(async (root, container) => {
        let current: PdfPreviewProps = {
            document: <Letter lines={['One', 'Two']} />,
            engine,
            fallback: 'Rendering …',
            ...props,
        }
        async function update(changes: Partial<PdfPreviewProps>) {
            current = { ...current, ...changes }
            await act(async () => root.render(<PdfPreview {...current} />))
        }
        await update({})
        await run({ ...screenOf(container), container, update })
    })
}

function isShown({ all }: Preview): boolean {
    return all('Elements on page 1').length > 0
}

clientTest('shows the pages of React components and follows them', async () => {
    const elements: PdfPreviewElement[] = []
    await withPreview(
        {
            toolbar: true,
            fileName: 'letter.pdf',
            onElementClick: (element) => void elements.push(element),
        },
        async (preview) => {
            const { all, container, get, until, update } = preview
            expect(container.textContent).toBe('Rendering …')
            await until(() => isShown(preview))
            const canvas = get('Page 1')
            await fire(get('Two'), 'click')
            expect(elements).toMatchObject([{ id: 'line-2', page: 0 }])

            // A new element with the same content renders nothing.
            canvas.drawing.take()
            await update({ document: <Letter lines={['One', 'Two']} /> })
            expect(canvas.drawing.take()).toEqual([])
            const changed = <Letter lines={['One', 'Three']} />
            await update({ document: changed })
            await until(() => container.textContent.includes('Three'))
            // The canvas stays, and with it the place in the document.
            expect(get('Page 1')).toBe(canvas)

            await until(() => all('Download PDF').length > 0)
            await withPageDocument(async ({ downloads }) => {
                await fire(get('Download PDF'), 'click')
                await until(() => downloads.length > 0)
                const [download] = downloads
                expect(download?.name).toBe('letter.pdf')
                expect(
                    same(
                        await download!.file,
                        await renderToPdf(changed, { engine }),
                    ),
                ).toBe(true)
            })
        },
    )
})

clientTest('takes documents without React components', async () => {
    await withPreview({ document: letter('Dear') }, async (preview) => {
        const { container, until, update } = preview
        await until(() => container.textContent.includes('Dear'))
        await update({ document: letter('Hello') })
        await until(() => container.textContent.includes('Hello'))
    })
})

clientTest('a missing document shows the fallback', async () => {
    await withPreview({ document: null }, async (preview) => {
        const { container, until, update } = preview
        expect(container.textContent).toBe('Rendering …')
        await update({ document: <Letter lines={['One']} /> })
        await until(() => isShown(preview))
        await update({ document: undefined })
        expect(container.textContent).toBe('Rendering …')
    })
})

clientTest(
    'another engine renders again, another callback does not',
    async () => {
        const used: string[] = []
        function named(name: string) {
            return () => {
                used.push(name)
                return engine
            }
        }
        await withPreview({ engine: named('first') }, async (preview) => {
            const { until, update } = preview
            await until(() => isShown(preview))
            expect(used).toEqual(['first'])
            await update({ engine: named('second') })
            expect(used).toEqual(['first'])
            await update({ document: <Letter lines={['One']} /> })
            await until(() => used.length === 2)
            expect(used).toEqual(['first', 'second'])

            const other: PdfPreviewRenderer = {
                renderPreview: (input, options) =>
                    engine.renderPreview(input, options),
            }
            const failed: unknown[] = []
            await update({
                engine: other,
                onError: (error) => failed.push(error),
            })
            await until(() => failed.length > 0)
            expect(String(failed[0])).toContain('`engine` is another object')
        })
    },
)

clientTest('shows why a component failed', async () => {
    const errors: unknown[] = []
    await withPreview(
        {
            document: <Letter lines={['Fail']} />,
            error: (error): ReactNode => <p>{String(error)}</p>,
            onError: (error) => void errors.push(error),
        },
        async (preview) => {
            const { container, until, update } = preview
            await until(() => errors.length > 0)
            expect(container.textContent).toBe('Error: no such customer')
            expect(Reflect.get(errors[0]!, 'componentStack')).toContain(
                'Letter',
            )
            await update({ document: <Letter lines={['One']} /> })
            await until(() => isShown(preview))
        },
    )
})

clientTest('errors that nobody sees go to the console', async () => {
    const logged = spyOn(console, 'error').mockImplementation(() => undefined)
    const failing = <Letter lines={['Fail']} />
    const failure = new Error('no such customer')
    /** What the console got; the renderer of React throws a copy of the error. */
    function messages() {
        return logged.mock.calls.flat().map(String)
    }
    try {
        await withPreview({ document: failing }, async ({ until, update }) => {
            await until(() => logged.mock.calls.length > 0)
            expect(messages()).toEqual([String(failure)])
            logged.mockClear()
            for (const seen of [{ error: 'Sorry' }, { onError: () => {} }]) {
                // eslint-disable-next-line no-await-in-loop -- One after another.
                await update({
                    error: undefined,
                    onError: undefined,
                    document: <Letter lines={['Fail', JSON.stringify(seen)]} />,
                    ...seen,
                })
                // eslint-disable-next-line no-await-in-loop -- Waits for the render.
                await act(() => Bun.sleep(50))
            }
        })
        await withReactRoot(async (root, container) => {
            await act(async () =>
                root.render(
                    <PdfPreview
                        input={1}
                        render={() => Promise.reject(failure)}
                    />,
                ),
            )
            await screenOf(container).until(() => logged.mock.calls.length > 0)
        })
        expect(logged.mock.calls).toEqual([[failure]])
    } finally {
        logged.mockRestore()
    }
})
