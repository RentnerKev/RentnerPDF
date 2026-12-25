import { expect, test } from 'bun:test'
import * as React from 'react'
import { useDocumentRender } from '../../../features/playground/Hooks/useDocumentRender.ts'
import type { BackendRenderResult } from '../../../../../src/engine/Types/backend.types.ts'
import { withReactRoot } from '../../../../../src/tests/react/client-root.ts'
import { pdfOf, servedWorker } from '../../../../../src/tests/worker/fakes.ts'

// Both sources export the same IR: the replacement must render again.
const source = 'export default { pages: [{ children: [] }] }'
function request(text: string) {
    return { kind: 'source', source: text, file: 'document.ts' } as const
}

test.skipIf(process.env.NODE_ENV === 'production')(
    'the playground cancels the superseded source and renders equivalent replacement IR',
    async () => {
        const { act, createElement, useLayoutEffect } = React
        const firstStarted = Promise.withResolvers<void>()
        const firstResult = Promise.withResolvers<BackendRenderResult>()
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
                await act(() => actual?.handler.handleSchedule(request(source)))
                await act(() => firstStarted.promise)
                expect(actual?.state.status).toBe('rendering')

                await act(() =>
                    actual?.handler.handleSchedule(request(`${source}\n`)),
                )
                // The superseded render's late result is dropped.
                await act(async () =>
                    firstResult.resolve({
                        pdf: pdfOf('early result'),
                        pageCount: 1,
                        warnings: [],
                        diagnostics: [],
                    }),
                )
                await act(() => secondStarted.promise)
                await act(() => Bun.sleep(5))
                expect(renders).toBe(2)
                expect(actual?.state.status).toBe('done')
                expect(actual?.state.pdfUrl).toBeDefined()
                expect(actual?.state.stats?.bytes).toBe(
                    pdfOf('replacement').byteLength,
                )

                await act(() => actual?.handler.handleSchedule(request('   ')))
                expect(actual?.state.status).toBe('idle')
                expect(actual?.state.pdfUrl).toBeUndefined()
            })
        } finally {
            // The playground drops the engine of a failed worker, so later
            // tests do not render with this one once it is closed.
            worker.port.dispatchEvent(new Event('error'))
            if (workerDescriptor === undefined) {
                Reflect.deleteProperty(globalThis, 'Worker')
            } else {
                Object.defineProperty(globalThis, 'Worker', workerDescriptor)
            }
            worker.close()
        }
    },
)

test.skipIf(process.env.NODE_ENV === 'production')(
    'syntax errors are located in the editor file',
    async () => {
        const { act, createElement, useLayoutEffect } = React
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
            await act(() =>
                actual?.handler.handleSchedule({
                    kind: 'source',
                    source: 'const a = 1\nconst = 2\n',
                    file: 'invoice.tsx',
                }),
            )
            await act(() => Bun.sleep(5))
            expect(actual?.state.status).toBe('failed')
            expect(actual?.state.problems).toEqual([
                {
                    kind: 'syntax',
                    message: 'Unexpected token',
                    location: { file: 'invoice.tsx', line: 2, column: 7 },
                },
            ])
        })
    },
)
