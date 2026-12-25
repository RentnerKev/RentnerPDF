/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import type { ViewerShellProps } from '../../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { ViewerInvoice } from '../../../../../react/Components/PdfViewer/Components/ViewerInvoice.tsx'
import type { HostElement } from '../../../client-root.ts'
import {
    fakeDocument,
    partOf,
    ready,
    tools,
    withViewer,
    type Screen,
} from '../viewer-screen.tsx'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

interface CoverScreen extends Screen {
    readonly sidebar: () => HostElement
    readonly panel: () => HostElement
    readonly focused: () => HostElement | null
    /** What the styles hide, by the name of its part. */
    readonly hidden: Set<string>
}

/** A viewer with the invoice tab; its styles hide the pages by default. */
async function withInvoiceTab(
    run: (screen: CoverScreen) => Promise<void>,
    props: Partial<ViewerShellProps> = {},
    hidden = new Set(['viewport']),
): Promise<void> {
    const name = 'getComputedStyle'
    const previous = Object.getOwnPropertyDescriptor(globalThis, name)
    Object.defineProperty(globalThis, name, {
        configurable: true,
        value: (element: HostElement) => ({
            visibility: [...hidden].some((part) =>
                element.matches(`[data-pdf-part~="${part}"]`),
            )
                ? 'hidden'
                : 'visible',
        }),
    })
    try {
        await withViewer(
            ready(fakeDocument()),
            async (screen) => {
                const body = screen.viewport.parentNode!
                await run({
                    ...screen,
                    hidden,
                    sidebar: () => partOf(body, 'sidebar'),
                    panel: () => partOf(body, 'invoicePanel'),
                    focused: () => body.ownerDocument.activeElement,
                })
                expect(screen.errors).toEqual([])
            },
            {
                tools: { ...tools, Invoice: ViewerInvoice },
                sidebar: 'invoice',
                ...props,
            },
        )
    } finally {
        if (previous) Object.defineProperty(globalThis, name, previous)
        else Reflect.deleteProperty(globalThis, name)
    }
}

function isShown(sidebar: HostElement) {
    return !sidebar.hidden && sidebar.style.display !== 'none'
}

clientTest('makes way for a page and comes back with the focus', () =>
    withInvoiceTab(
        async ({ click, focused, get, panel, sidebar, viewport, update }) => {
            const tab = panel()
            tab.focus()
            await update({ page: 2 })
            expect(isShown(sidebar())).toBe(false)
            expect(get('Toggle sidebar').getAttribute('aria-expanded')).toBe(
                'false',
            )
            expect(viewport.scrollTop).toBeGreaterThan(0)
            expect(focused()).toBe(viewport)

            await click('Toggle sidebar')
            expect(isShown(sidebar())).toBe(true)
            // The same element, with the place of the reader.
            expect(panel()).toBe(tab)
            expect(focused()).toBe(tab)
        },
    ),
)

clientTest('stays beside pages that a wide viewer shows', () =>
    withInvoiceTab(
        async ({ focused, panel, sidebar, update }) => {
            panel().focus()
            await update({ page: 2 })
            expect(isShown(sidebar())).toBe(true)
            expect(focused()).toBe(panel())
        },
        {},
        new Set(),
    ),
)

clientTest('leaves the focus outside the sidebar where it is', () =>
    withInvoiceTab(async ({ click, focused, get, sidebar, update }) => {
        get('Toggle sidebar').focus()
        await update({ page: 2 })
        expect(isShown(sidebar())).toBe(false)
        expect(focused()).toBe(get('Toggle sidebar'))
        await click('Toggle sidebar')
        expect(isShown(sidebar())).toBe(true)
        expect(focused()).toBe(get('Toggle sidebar'))
    }),
)

clientTest('shows the thumbnails where no button brings the tab back', () =>
    withInvoiceTab(
        async ({ all, get, sidebar, update }) => {
            await update({ page: 2 })
            expect(isShown(sidebar())).toBe(true)
            expect(all('Invoice data')).toEqual([])
            expect(get('Page thumbnails')).toBeDefined()
        },
        { toolbar: { sidebar: false } },
    ),
)

clientTest('keeps the tab of a viewer that the app hides as a whole', () =>
    withInvoiceTab(
        async ({ sidebar, update }) => {
            await update({ page: 2 })
            expect(isShown(sidebar())).toBe(true)
        },
        {},
        new Set(['viewport', 'invoicePanel']),
    ),
)
