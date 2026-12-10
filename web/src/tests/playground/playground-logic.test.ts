// The playground's document handling: loading examples into the editor and
// showing the problems of an app file's build.
import { expect, test } from 'bun:test'
import * as React from 'react'
import type { PlaygroundLogicResult as Logic } from '../../../playground/src/features/playground/Types/playground.ts'
import type { AppFileBuild } from '../../../playground/src/lib/dev/Types/dev-server.ts'
import { withReactRoot } from '../react/client-root.ts'

// The hook's module uses DOM types that the tests' TypeScript project
// leaves out, so it is imported by URL, outside the type check.
const { usePlaygroundLogic } = (await import(
    new URL(
        '../../../playground/src/features/playground/Hooks/usePlaygroundLogic.ts',
        import.meta.url,
    ).href
)) as { usePlaygroundLogic: () => Logic }

/** Replaces globals until the returned restore runs. */
function replaceGlobals(values: Readonly<Record<string, unknown>>): () => void {
    const previous = Object.entries(values).map(([name, value]) => {
        const descriptor = Object.getOwnPropertyDescriptor(globalThis, name)
        Object.defineProperty(globalThis, name, { configurable: true, value })
        return { name, descriptor }
    })
    return () => {
        for (const { name, descriptor } of previous) {
            if (descriptor === undefined)
                Reflect.deleteProperty(globalThis, name)
            else Object.defineProperty(globalThis, name, descriptor)
        }
    }
}

/** Answers `fetch` from `responses` by URL; other URLs get HTTP 404. */
const serve = (responses: Readonly<Record<string, string | Promise<string>>>) =>
    replaceGlobals({
        fetch: async (input: string): Promise<Response> => {
            const body = responses[input]
            return body === undefined
                ? new Response('', { status: 404 })
                : new Response(await body)
        },
    })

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

test.skipIf(process.env.NODE_ENV === 'production')(
    "an app file's problems link only to the sources of its bundle",
    async () => {
        const { act } = React
        const build: AppFileBuild = {
            id: 'src-invoice-tsx',
            file: 'src/invoice.tsx',
            version: 1,
            files: ['src/header.tsx', 'src/invoice.tsx'],
            ok: false,
            errors: [
                {
                    message: 'Could not resolve: "fs"',
                    file: 'node_modules/pkg/index.js',
                    line: 3,
                },
                {
                    message: 'Unexpected token',
                    file: 'src/header.tsx',
                    line: 2,
                },
                {
                    message: 'Could not resolve: "./data.json"',
                    file: 'src/invoice.tsx',
                    line: 1,
                    column: 25,
                },
            ],
        }
        const restore = serve({
            'examples/invoice.tsx': '// invoice\n',
            '/api/app-files': JSON.stringify([
                { id: build.id, file: build.file, version: build.version },
            ]),
            '/api/app-files/src-invoice-tsx': JSON.stringify(build),
            '/api/app-files/src-invoice-tsx/source?file=src%2Finvoice.tsx':
                '// app invoice\n',
        })
        const restoreEvents = replaceGlobals({
            EventSource: class {
                addEventListener(): void {}
                close(): void {}
            },
        })
        const development = process.env.PLAYGROUND_DEV
        process.env.PLAYGROUND_DEV = 'true'
        try {
            await withPlayground(async (logic) => {
                await act(() => Bun.sleep(5))
                expect(logic()?.state.appFiles).toHaveLength(1)
                await act(() =>
                    logic()?.handler.handleSelectDocument(
                        select('app:src-invoice-tsx'),
                    ),
                )
                await act(() => Bun.sleep(5))
                expect(logic()?.state.source).toBe('// app invoice\n')
                expect(
                    logic()?.state.problems.map(({ location, canReveal }) => [
                        location?.file,
                        canReveal,
                    ]),
                ).toEqual([
                    ['node_modules/pkg/index.js', false],
                    ['src/header.tsx', true],
                    ['src/invoice.tsx', true],
                ])
            })
        } finally {
            if (development === undefined) delete process.env.PLAYGROUND_DEV
            else process.env.PLAYGROUND_DEV = development
            restoreEvents()
            restore()
        }
    },
)
