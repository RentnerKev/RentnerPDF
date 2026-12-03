import { expect, spyOn, test } from 'bun:test'
import * as React from 'react'
import { useDocumentRender } from '../../../playground/src/features/playground/Hooks/useDocumentRender.ts'
import type { BackendRenderResult } from '../../engine/Types/backend.ts'
import { withReactRoot } from '../react/client-root.ts'
import { pdfOf, servedWorker } from '../worker/fakes.ts'

const compiledDocument = 'export default { pages: [{ children: [] }] }'

test.skipIf(process.env.NODE_ENV === 'production')(
    'the playground cancels the superseded source and renders equivalent replacement IR',
    async () => {
        const { act, createElement, useLayoutEffect } = React
        const firstStarted = Promise.withResolvers<void>()
        const firstResult = Promise.withResolvers<BackendRenderResult>()
        const replacement = Promise.withResolvers<Response>()
        const secondStarted = Promise.withResolvers<void>()
        let renders = 0
        const worker = servedWorker({
            render: () => {
                renders += 1
                if (renders === 1) {
                    firstStarted.resolve()
                    return firstResult.promise
                }
                secondStarted.resolve()
                return {
                    pdf: pdfOf('replacement'),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                }
            },
        })
        const workerDescriptor = Object.getOwnPropertyDescriptor(
            globalThis,
            'Worker',
        )
        Object.defineProperty(globalThis, 'Worker', {
            configurable: true,
            value: function PlaygroundWorker() {
                return worker.port
            },
        })
        const signals: (AbortSignal | null | undefined)[] = []
        const mockFetch = async (
            _url: Parameters<typeof globalThis.fetch>[0],
            init?: Parameters<typeof globalThis.fetch>[1],
        ) => {
            signals.push(init?.signal)
            return signals.length === 1
                ? Response.json({ ok: true, code: compiledDocument })
                : replacement.promise
        }
        const fetch = spyOn(globalThis, 'fetch').mockImplementation(
            Object.assign(mockFetch, {
                preconnect: globalThis.fetch.preconnect,
            }),
        )
        try {
            let actual: ReturnType<typeof useDocumentRender> | undefined
            function Probe() {
                const render = useDocumentRender()
                useLayoutEffect(() => {
                    actual = render
                }, [render])
                return null
            }
            await withReactRoot(async (root) => {
                await act(() => root.render(createElement(Probe)))
                expect(actual?.state.status).toBe('idle')
                await act(() => actual?.handler.handleSchedule('first source'))
                await act(() => firstStarted.promise)
                expect(actual?.state.status).toBe('rendering')

                await act(() =>
                    actual?.handler.handleSchedule('replacement source'),
                )
                expect(signals[0]?.aborted).toBe(true)
                expect(actual?.state.status).toBe('loading')
                await act(async () =>
                    firstResult.resolve({
                        pdf: pdfOf('early result'),
                        pageCount: 1,
                        warnings: [],
                        diagnostics: [],
                    }),
                )
                expect(actual?.state.pdfUrl).toBeUndefined()

                await act(async () =>
                    replacement.resolve(
                        Response.json({ ok: true, code: compiledDocument }),
                    ),
                )
                await act(() => secondStarted.promise)
                await act(() => Bun.sleep(5))
                expect(renders).toBe(2)
                expect(actual?.state.status).toBe('done')
                expect(actual?.state.pdfUrl).toBeDefined()

                await act(() => actual?.handler.handleSchedule('   '))
                expect(signals[1]?.aborted).toBe(true)
                expect(actual?.state.status).toBe('idle')
                expect(actual?.state.pdfUrl).toBeUndefined()
            })
        } finally {
            fetch.mockRestore()
            if (workerDescriptor === undefined) {
                Reflect.deleteProperty(globalThis, 'Worker')
            } else {
                Object.defineProperty(globalThis, 'Worker', workerDescriptor)
            }
            worker.close()
        }
    },
)
