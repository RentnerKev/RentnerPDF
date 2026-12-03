import { expect, spyOn, test } from 'bun:test'
import { resolveObjectURL } from 'node:buffer'
import * as React from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { Document } from '../../components/components.ts'
import type { RenderInput } from '../../engine/Types/engine.ts'
import type { RenderResult } from '../../engine/Types/render-result.ts'
import { document } from '../../ir/factories.ts'
import { createElement as pdfElement } from '../../jsx/element.ts'
import { PdfPreview } from '../../react/pdf-preview.ts'
import type { PdfRenderer, UsePdfState } from '../../react/Types/preview.ts'
import { usePdf } from '../../react/use-pdf.ts'

const { act, createElement, useEffect } = React

// The probe returns null, so ReactDOM only needs an event target container.
async function withReactRoot(
    run: (root: Root) => Promise<void>,
): Promise<void> {
    const ownerDocument = Object.assign(new EventTarget(), { body: null })
    const container = Object.assign(new EventTarget(), {
        nodeType: 1,
        tagName: 'DIV',
        namespaceURI: 'http://www.w3.org/1999/xhtml',
        ownerDocument,
        textContent: '',
    })
    const globals = {
        window: { document: ownerDocument, HTMLIFrameElement: EventTarget },
        IS_REACT_ACT_ENVIRONMENT: true,
    }
    const previous = Object.entries(globals).map(([name, value]) => {
        const descriptor = Object.getOwnPropertyDescriptor(globalThis, name)
        Object.defineProperty(globalThis, name, { value, configurable: true })
        return { name, descriptor }
    })
    let root: Root | undefined
    try {
        root = createRoot(container as unknown as Element)
        await run(root)
    } finally {
        try {
            await act(() => root?.unmount())
        } finally {
            for (const { name, descriptor } of previous) {
                if (descriptor === undefined)
                    Reflect.deleteProperty(globalThis, name)
                else Object.defineProperty(globalThis, name, descriptor)
            }
        }
    }
}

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
}

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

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
            const show = (input: RenderInput | null | undefined) =>
                act(() => root.render(createElement(Probe, { input })))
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
            expect(actual).toMatchObject({ ...pdf, status: 'done' })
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
    'usePdf releases a completed URL when the input clears before the commit',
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
                const show = (input: RenderInput | null) =>
                    root.render(createElement(Probe, { input }))
                await act(() => show(document({ title: 'Pending' })))
                await act(() => Bun.sleep(5))
                await act(async () => {
                    completion.resolve(pdf)
                    await completion.promise
                    show(null)
                })
                const url = objectUrl.mock.results[0]?.value
                if (typeof url !== 'string')
                    throw new Error('Expected a PDF URL')
                expect(resolveObjectURL(url)).toBeUndefined()
            })
        } finally {
            for (const { value } of objectUrl.mock.results) {
                if (typeof value === 'string') URL.revokeObjectURL(value)
            }
            objectUrl.mockRestore()
        }
    },
)

const DatedDocument = ({ date }: { date: Date }) =>
    pdfElement(Document, { title: String(date.getTime()) })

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

const unusedEngine = () => {
    throw new Error('A missing document must never need an engine')
}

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
