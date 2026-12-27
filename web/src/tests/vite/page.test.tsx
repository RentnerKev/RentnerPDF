/** @jsxImportSource react */
// The components that the pages of `vite dev` get, with the events of a
// development server that the tests make up.
import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import * as React from 'react'
import * as packageReact from '../../react.ts'
import type { PdfViewerProps } from '../../viewer.ts'
import * as packageViewer from '../../viewer.ts'
import { DOCUMENT_CHANGE } from '../../vite/page/document-change.ts'
import type { HotLike } from '../../vite/page/Types/hot.types.ts'
import { screenOf, withReactRoot } from '../react/client-root.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

const listeners = new Set<() => void>()
const hot: HotLike = {
    on(event, listener) {
        expect(event).toBe(DOCUMENT_CHANGE)
        listeners.add(listener)
    },
    off: (_event, listener) => void listeners.delete(listener),
}
await mock.module('../../vite/page/hot.ts', () => ({ hot }))
const pageReact = await import('../../vite/page/react.ts')
const pageViewer = await import('../../vite/page/viewer.ts')
const { useRefreshedViewer } =
    await import('../../vite/page/Hooks/useRefreshedViewer.ts')

/** What the development server sends after a change of a document. */
function changeDocument(): void {
    for (const listener of listeners) listener()
}

afterEach(() => expect(listeners.size).toBe(0))

test('the page modules export what the entry points do', () => {
    expect(Object.keys(pageReact).toSorted()).toEqual(
        Object.keys(packageReact).toSorted(),
    )
    expect(Object.keys(pageViewer).toSorted()).toEqual(
        Object.keys(packageViewer).toSorted(),
    )
    expect(pageViewer.default).toBe(pageViewer.PdfViewer)
    expect(pageViewer.PdfViewer).not.toBe(packageViewer.PdfViewer)
    expect(pageReact.PdfPreview).not.toBe(packageReact.PdfPreview)
})

/** Runs the hook of the viewer; `shown` are the props that it returns. */
async function withViewer(
    run: (viewer: {
        readonly shown: () => PdfViewerProps
        readonly update: (props: PdfViewerProps) => Promise<void>
        readonly until: (condition: () => boolean) => Promise<void>
    }) => Promise<void>,
): Promise<void> {
    let shown: PdfViewerProps | undefined
    function Viewer(props: PdfViewerProps) {
        shown = useRefreshedViewer(props)
        return null
    }
    await withReactRoot((root, container) =>
        run({
            shown: () => shown!,
            update: (props) =>
                React.act(async () => root.render(<Viewer {...props} />)),
            until: screenOf(container).until,
        }),
    )
}

clientTest('the viewer loads its URL again and stays at its page', async () => {
    const pages: number[] = []
    function handlePageChange(page: number) {
        pages.push(page)
    }
    await withViewer(async ({ shown, update, until }) => {
        const props = {
            source: '/api/invoice#view',
            title: 'Invoice',
            onPageChange: handlePageChange,
        }
        await update(props)
        expect(shown()).toMatchObject({
            source: '/api/invoice#view',
            page: undefined,
            title: 'Invoice',
        })
        shown().onPageChange?.(3)
        expect(pages).toEqual([3])
        changeDocument()
        await until(() => shown().source === '/api/invoice#view#1')
        expect(shown().page).toBe(3)
        shown().onPageChange?.(4)
        expect(shown().page).toBe(3)
        changeDocument()
        await until(() => shown().source === '/api/invoice#view#2')
        expect(shown().page).toBe(4)

        // Another document starts at its first page, or where the app wants.
        await update({ ...props, source: new URL('https://example.test/a') })
        expect(shown().source).toBe('https://example.test/a#2')
        expect(shown().page).toBeUndefined()
        // So does one that was open before, also after the next change.
        await update(props)
        expect(shown().page).toBeUndefined()
        changeDocument()
        await until(() => shown().source === '/api/invoice#view#3')
        expect(shown().page).toBeUndefined()
        await update({ ...props, page: 2 })
        expect(shown().page).toBe(2)
    })
})

clientTest('the viewer keeps bytes and documents', async () => {
    await withViewer(async ({ shown, update }) => {
        const props = { source: new Blob(['%PDF-']) }
        await update(props)
        await React.act(async () => {
            changeDocument()
            await Bun.sleep(100)
        })
        expect(shown().source).toBe(props.source)
    })
})

clientTest('several changes in a row refresh once', async () => {
    await withViewer(async ({ shown, update }) => {
        // Even this fragment gets another value.
        await update({ source: '/api/invoice#1' })
        await React.act(async () => {
            changeDocument()
            changeDocument()
            await Bun.sleep(200)
        })
        expect(shown().source).toBe('/api/invoice#1#1')
    })
})

clientTest('the preview renders the same input again', async () => {
    const inputs: unknown[] = []
    async function render(input: unknown): Promise<never> {
        inputs.push(input)
        throw new Error('No pages in this test')
    }
    const input = { number: 'RE-1' }
    await withReactRoot(async (root, container) => {
        const { until } = screenOf(container)
        await React.act(async () =>
            root.render(
                <pageReact.PdfPreview
                    input={input}
                    render={render}
                    onError={() => undefined}
                />,
            ),
        )
        await until(() => inputs.length === 1)
        changeDocument()
        await until(() => inputs.length === 2)
        expect(inputs).toEqual([input, input])
    })
})

clientTest('the preview asks its route again', async () => {
    const urls: string[] = []
    const fetched = spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            async (url: string | URL | Request) => {
                urls.push(url instanceof Request ? url.url : url.toString())
                return new Response(null, { status: 500 })
            },
            { preconnect: fetch.preconnect },
        ),
    )
    try {
        await withReactRoot(async (root, container) => {
            const { until } = screenOf(container)
            await React.act(async () =>
                root.render(
                    <pageReact.PdfPreview
                        input={1}
                        render="/api/preview"
                        onError={() => undefined}
                    />,
                ),
            )
            await until(() => urls.length === 1)
            changeDocument()
            await until(() => urls.length === 2)
            expect(urls).toEqual(['/api/preview', '/api/preview#1'])
        })
    } finally {
        fetched.mockRestore()
    }
})

clientTest('the preview in a frame stays as it is', async () => {
    await withReactRoot(async (root, container) => {
        await React.act(async () =>
            root.render(
                <pageReact.PdfPreview
                    document={undefined}
                    engine={() => Promise.reject(new Error('Not used'))}
                    fallback="No document yet"
                />,
            ),
        )
        expect(container.textContent).toBe('No document yet')
    })
})
