// The playground's document handling: loading examples into the editor.
import { expect, test } from 'bun:test'
import * as React from 'react'
import type { PlaygroundLogicResult as Logic } from '../../../playground/src/features/playground/Types/playground.ts'
import { withReactRoot } from '../react/client-root.ts'

// The hook's module uses DOM types that the tests' TypeScript project
// leaves out, so it is imported by URL, outside the type check.
const { usePlaygroundLogic } = (await import(
    new URL(
        '../../../playground/src/features/playground/Hooks/usePlaygroundLogic.ts',
        import.meta.url,
    ).href
)) as { usePlaygroundLogic: () => Logic }

/** Answers `fetch` from `responses` by URL until the returned restore runs. */
function serve(
    responses: Readonly<Record<string, string | Promise<string>>>,
): () => void {
    const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'fetch')
    Object.defineProperty(globalThis, 'fetch', {
        configurable: true,
        value: async (input: string): Promise<Response> => {
            const body = responses[input]
            return body === undefined
                ? new Response('', { status: 404 })
                : new Response(await body)
        },
    })
    return () => {
        if (descriptor === undefined) Reflect.deleteProperty(globalThis, 'fetch')
        else Object.defineProperty(globalThis, 'fetch', descriptor)
    }
}

/** Mounts the playground's logic; `run` reads the latest result. */
async function withPlayground(
    run: (logic: () => Logic | undefined) => Promise<void>,
): Promise<void> {
    const { act, createElement, useLayoutEffect } = React
    let actual: Logic | undefined
    function Probe() {
        const logic = usePlaygroundLogic()
        useLayoutEffect(() => {
            actual = logic
        })
        return null
    }
    await withReactRoot(async (root) => {
        await act(() => root.render(createElement(Probe)))
        await run(() => actual)
    })
}

/** The picker's change to `value`: only its target's value is read. */
const select = (value: string) =>
    ({ target: { value } }) as unknown as React.ChangeEvent<HTMLSelectElement>

test.skipIf(process.env.NODE_ENV === 'production')(
    'typing while a picked example loads edits the new document',
    async () => {
        const { act } = React
        const report = Promise.withResolvers<string>()
        const restore = serve({
            'examples/invoice.tsx': '// invoice\n',
            'examples/report.tsx': report.promise,
        })
        try {
            await withPlayground(async (logic) => {
                await act(() => Bun.sleep(5))
                expect(logic()?.state.source).toBe('// invoice\n')

                await act(() =>
                    logic()?.handler.handleSelectDocument(
                        select('example:report'),
                    ),
                )
                // The invoice's text is gone while the report loads.
                expect(logic()?.state).toMatchObject({
                    file: 'report.tsx',
                    source: '',
                })
                await act(() => logic()?.handler.handleSourceChange('x'))
                await act(async () => report.resolve('// report\n'))
                await act(() => Bun.sleep(5))
                // The typed text stays and belongs to the report.
                expect(logic()?.state).toMatchObject({
                    file: 'report.tsx',
                    source: 'x',
                    isEdited: true,
                    downloadName: 'report.pdf',
                })

                await act(() => logic()?.handler.handleReset())
                expect(logic()?.state.source).toBe('// report\n')
            })
        } finally {
            restore()
        }
    },
)
