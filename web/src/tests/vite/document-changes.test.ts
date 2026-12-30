import { afterEach, beforeEach, describe, expect, jest, test } from 'bun:test'
import {
    belongsToPdf,
    documentChanges,
    packageImports,
} from '../../vite/document-changes.ts'
import type { ModuleLike } from '../../vite/Types/document-changes.types.ts'

describe('the imports from the package', () => {
    test('are the names without their types', () => {
        expect(
            packageImports(`
                import { useState } from 'react'
                import { type TableColumn, Document, Page as Sheet } from '@rentnerkev/pdf/react'
                import type { Engine } from "@rentnerkev/pdf"
                import {
                    formatAmount,
                    numberFormat,
                } from '@rentnerkev/pdf'
                export { themeFromCssFile } from '@rentnerkev/pdf/node'
            `),
        ).toEqual([
            'Document',
            'Page',
            'formatAmount',
            'numberFormat',
            'themeFromCssFile',
        ])
    })

    test('are everything for a namespace and a dynamic import', () => {
        expect(
            packageImports("import * as Pdf from '@rentnerkev/pdf'"),
        ).toEqual(['*'])
        expect(
            packageImports(
                "const { render } = await import('@rentnerkev/pdf')",
            ),
        ).toEqual(['*'])
        expect(packageImports("export * from '@rentnerkev/pdf'")).toEqual(['*'])
    })

    test('come from no other entry point or package', () => {
        for (const name of [
            '@rentnerkev/pdf/viewer',
            '@rentnerkev/pdf/vite',
            '@rentnerkev/pdf/viewer/core',
            '@rentnerkev/pdf-tools',
        ])
            expect(packageImports(`import { a } from '${name}'`)).toEqual([])
    })
})

interface TestModule extends ModuleLike {
    readonly importers: Set<ModuleLike>
    readonly importedModules: Set<ModuleLike>
}

/** The modules of an app: each name with the names that it imports. */
function graph(
    app: Readonly<Record<string, readonly string[]>>,
): Record<string, TestModule> {
    const modules: Record<string, TestModule> = {}
    function find(id: string): TestModule {
        return (modules[id] ??= {
            id,
            importers: new Set(),
            importedModules: new Set(),
        })
    }
    for (const [id, imports] of Object.entries(app))
        for (const name of imports) {
            find(id).importedModules.add(find(name))
            find(name).importers.add(find(id))
        }
    return modules
}

/** A TanStack Start app as its server sees it. */
const app = graph({
    'server-entry.ts': ['router.ts'],
    'router.ts': [
        'routes/index.tsx',
        'routes/editor.tsx',
        'routes/api/invoice.ts',
        'routes/api/status.ts',
    ],
    'routes/index.tsx': ['button.tsx'],
    'routes/editor.tsx': ['button.tsx', 'format.ts'],
    'routes/api/invoice.ts': ['load-invoice.ts', 'render-invoice.ts'],
    'routes/api/status.ts': ['status.ts'],
    'render-invoice.ts': ['invoice.tsx', 'engine.ts'],
    'load-invoice.ts': ['database.ts', 'format.ts'],
    'invoice.tsx': ['total.tsx', 'tokens.ts'],
    'total.tsx': ['format.ts', 'tokens.ts'],
    'tokens.ts': ['format.ts'],
    'status.ts': ['clock.ts'],
})
const makers = new Set(['engine.ts', 'invoice.tsx'])
const onPage = new Set([
    'router.ts',
    'routes/index.tsx',
    'routes/editor.tsx',
    'button.tsx',
    'format.ts',
])

function belongs(name: string): boolean {
    return belongsToPdf(
        [app[name]!],
        ({ id }) => makers.has(id!),
        ({ id }) => onPage.has(id!),
    )
}

describe('a PDF depends on', () => {
    test('its components, their tokens and what they share with pages', () => {
        for (const name of [
            'invoice.tsx',
            'total.tsx',
            'tokens.ts',
            'format.ts',
        ])
            expect([name, belongs(name)]).toEqual([name, true])
    })

    test('the data and the route that hand it to the document', () => {
        for (const name of [
            'database.ts',
            'load-invoice.ts',
            'render-invoice.ts',
            'routes/api/invoice.ts',
        ])
            expect([name, belongs(name)]).toEqual([name, true])
    })

    test('no other module of the server and of the pages', () => {
        for (const name of [
            'status.ts',
            'clock.ts',
            'routes/api/status.ts',
            'routes/index.tsx',
            'routes/editor.tsx',
            'button.tsx',
        ])
            expect([name, belongs(name)]).toEqual([name, false])
    })

    test('modules that import each other', () => {
        const circle = graph({
            'a.ts': ['b.ts'],
            'b.ts': ['c.ts'],
            'c.ts': ['a.ts', 'document.tsx'],
        })
        for (const name of ['a.ts', 'b.ts', 'c.ts'])
            expect(
                belongsToPdf(
                    [circle[name]!],
                    ({ id }) => id === 'document.tsx',
                    () => false,
                ),
            ).toBeTrue()
        expect(
            belongsToPdf(
                [circle['a.ts']!],
                () => false,
                () => false,
            ),
        ).toBeFalse()
    })
})

/** Follows a server with pages; `sent` lists the events for them. */
function followServer() {
    const sent: string[] = []
    function environment(consumer: 'client' | 'server') {
        return {
            config: { consumer },
            moduleGraph: { getModuleById: () => undefined },
            hot: {
                send: ({ event }: { readonly event: string }) =>
                    void sent.push(`${consumer} ${event}`),
            },
        }
    }
    const changes = documentChanges()
    changes.connect({
        client: environment('client'),
        ssr: environment('server'),
    })
    return { changes, sent }
}

describe('the development server', () => {
    beforeEach(() => void jest.useFakeTimers())
    afterEach(() => void jest.useRealTimers())

    const invoice = `import { Document } from '@rentnerkev/pdf/react'`
    const modules = graph({
        'editor.tsx': ['render.ts'],
        'render.ts': ['invoice.tsx'],
        'invoice.tsx': ['total.tsx'],
        'total.tsx': ['words.ts'],
    })

    test('tells its pages once about the changes of a moment', () => {
        const { changes, sent } = followServer()
        changes.read(invoice, 'invoice.tsx', 'server')
        changes.change([modules['total.tsx']!])
        changes.change([modules['invoice.tsx']!])
        expect(sent).toEqual([])
        jest.advanceTimersByTime(1_000)
        expect(sent).toEqual(['client rentnerpdf:document-change'])
    })

    test('forgets a module that no longer makes a PDF', () => {
        const { changes, sent } = followServer()
        changes.read(invoice, 'invoice.tsx', 'server')
        changes.read('export const invoice = 1', 'invoice.tsx', 'server')
        changes.change([modules['invoice.tsx']!])
        jest.advanceTimersByTime(1_000)
        expect(sent).toEqual([])
    })

    test('leaves out the modules of a page with a viewer or a preview', () => {
        const { changes, sent } = followServer()
        for (const [id, code] of [
            [
                'editor.tsx',
                `import { PdfPreview, type PreviewRender } from '@rentnerkev/pdf/react'`,
            ],
            ['render.ts', `import { formatAmount } from '@rentnerkev/pdf'`],
        ] as const) {
            changes.read(code, id, 'client')
            changes.change([modules[id]!])
        }
        jest.advanceTimersByTime(1_000)
        expect(sent).toEqual([])
    })

    test('a received invoice is a PDF of the server alone', () => {
        const received = `import { openInvoice } from '@rentnerkev/pdf'`
        for (const [consumer, events] of [
            ['client', []],
            ['server', ['client rentnerpdf:document-change']],
        ] as const) {
            const { changes, sent } = followServer()
            changes.read(received, 'render.ts', consumer)
            changes.change([modules['render.ts']!])
            jest.advanceTimersByTime(1_000)
            expect(sent).toEqual([...events])
        }
    })

    test('knows a module whose page gets only a part of it', () => {
        const { changes, sent } = followServer()
        changes.read(invoice, 'render.ts', 'server')
        changes.read('export const route = 1', 'render.ts', 'client')
        changes.change([modules['total.tsx']!])
        jest.advanceTimersByTime(1_000)
        expect(sent).toEqual(['client rentnerpdf:document-change'])
    })

    test('updates the modules that render a component on the page', () => {
        const { changes } = followServer()
        changes.read(invoice, 'invoice.tsx', 'client')
        changes.read(invoice, 'total.tsx', 'client')
        changes.read(
            `import { renderToPreview } from '@rentnerkev/pdf/react'`,
            'render.ts',
            'client',
        )
        function updates(name: string) {
            return changes.updates([modules[name]!])?.map(({ id }) => id)
        }
        expect(updates('words.ts')).toEqual([
            'words.ts',
            'invoice.tsx',
            'render.ts',
        ])
        expect(updates('invoice.tsx')).toEqual(['invoice.tsx', 'render.ts'])
        expect(updates('render.ts')).toBeUndefined()
        expect(updates('editor.tsx')).toBeUndefined()
    })

    test('updates only the page that holds its own document', () => {
        const { changes } = followServer()
        for (const viewer of [
            `import { Document, PdfPreview } from '@rentnerkev/pdf/react'`,
            `${invoice}\nimport PdfViewer from '@rentnerkev/pdf/viewer'`,
        ]) {
            changes.read(viewer, 'render.ts', 'client')
            expect(changes.updates([modules['render.ts']!])).toBeUndefined()
        }
    })
})
