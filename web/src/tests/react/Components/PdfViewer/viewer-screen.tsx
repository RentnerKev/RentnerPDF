/** @jsxImportSource react */
// A viewer on a document that the tests make up.
import * as React from 'react'
import type {
    PdfOutlineItem,
    PdfPageContent,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'
import type {
    ViewerDocumentState,
    ViewerShellProps,
    ViewerTools,
} from '../../../../react/Components/PdfViewer/Types/viewer.types.ts'
import { ViewerSearchBar } from '../../../../react/Components/PdfViewer/Components/ViewerSearchBar.tsx'
import { ViewerShell } from '../../../../react/Components/PdfViewer/Components/ViewerShell.tsx'
import { ViewerSidebar } from '../../../../react/Components/PdfViewer/Components/ViewerSidebar.tsx'
import { ViewerToolbar } from '../../../../react/Components/PdfViewer/Components/ViewerToolbar.tsx'
import {
    fire,
    screenOf,
    withReactRoot,
    type HostElement,
} from '../../client-root.ts'

export const tools: ViewerTools = {
    Toolbar: ViewerToolbar,
    SearchBar: ViewerSearchBar,
    Sidebar: ViewerSidebar,
}

export const size = { width: 600, height: 800 }
export const box = { x: 50, y: 100, width: 80, height: 10 }
export const emptyPage: PdfPageContent = { text: [], links: [], fields: [] }

export const contents: readonly PdfPageContent[] = [
    {
        text: [
            { ...box, text: 'Invoice 42' },
            { ...box, y: 200, text: 'see invoice 41', angle: 90 },
        ],
        links: [
            { ...box, href: 'https://example.test/terms' },
            { ...box, href: 'javascript:alert(1)' },
            { ...box, page: 2, top: 300, left: 10 },
            { ...box, page: 99 },
        ],
        fields: [],
    },
    { ...emptyPage, text: [{ ...box, text: 'Nothing to pay' }] },
    { ...emptyPage, text: [{ ...box, text: 'Last invoice' }] },
]

const outline: readonly PdfOutlineItem[] = [
    {
        title: 'Terms',
        page: 1,
        top: 120,
        children: [{ title: 'Payment', page: 2, children: [] }],
    },
    { title: 'Notes', children: [] },
]

/** A document of three pages that records what the viewer asks it for. */
export function fakeDocument(
    overrides: Partial<PdfViewerDocument> = {},
): PdfViewerDocument & { readonly rendered: string[] } {
    const rendered: string[] = []
    return {
        rendered,
        pageCount: contents.length,
        isEncrypted: false,
        getOutline: async () => outline,
        getInvoiceFile: async () => undefined,
        getPageSize: () => size,
        getPageContent: async (index) => contents[index] ?? emptyPage,
        getPdfBlob: async () => new Blob(['%PDF-']),
        renderPage: async (index, { scale = 1, priority } = {}) => {
            rendered.push(`${priority} ${index + 1}`)
            return {
                width: Math.round(size.width * scale),
                height: Math.round(size.height * scale),
                rgba: new Uint8ClampedArray(4),
            }
        },
        close() {},
        ...overrides,
    }
}

export function ready(
    document: PdfViewerDocument,
    session: object = document,
): ViewerDocumentState {
    return {
        status: 'ready',
        document,
        sizes: Array.from({ length: document.pageCount }, (_, index) =>
            document.getPageSize(index),
        ),
        session,
    }
}

export interface Screen {
    readonly errors: readonly unknown[]
    readonly viewport: HostElement
    /** Everything with this accessible name. */
    readonly all: (label: string) => HostElement[]
    readonly get: (label: string) => HostElement
    readonly click: (label: string) => Promise<Event>
    /** Presses a key with the focus on the pages. */
    readonly press: (
        key: string,
        modifiers?: Readonly<Record<string, unknown>>,
    ) => Promise<Event>
    /** Waits for work that the viewer starts after a pause. */
    readonly until: (condition: () => boolean) => Promise<void>
    readonly update: (props: Partial<ViewerShellProps>) => Promise<void>
}

/** The element with a `data-pdf-part`, whatever the language calls it. */
export function partOf(container: HostElement, part: string): HostElement {
    const [element] = container.findAll((child) =>
        (child.getAttribute('data-pdf-part') ?? '').split(' ').includes(part),
    )
    if (element === undefined) throw new Error(`No part "${part}"`)
    return element
}

export async function withViewer(
    document: ViewerDocumentState,
    run: (screen: Screen) => Promise<void>,
    props: Partial<ViewerShellProps> = {},
    Viewer: React.ComponentType<ViewerShellProps> = ViewerShell,
): Promise<void> {
    const errors: unknown[] = []
    function onError(error: unknown) {
        errors.push(error)
    }
    await withReactRoot(async (root, container) => {
        let current = props
        async function update(changes: Partial<ViewerShellProps>) {
            current = { ...current, ...changes }
            await React.act(async () =>
                root.render(
                    <Viewer
                        document={document}
                        tools={tools}
                        onError={onError}
                        {...current}
                    />,
                ),
            )
        }
        await update({})
        const { all, get, until } = screenOf(container)
        const viewport = partOf(container, 'viewport')
        await run({
            errors,
            viewport,
            all,
            get,
            update,
            click: async (label) => fire(get(label), 'click'),
            press: async (key, modifiers) =>
                fire(viewport, 'keydown', { key, ...modifiers }),
            until,
        })
    })
}

/** Picks an option from a select of the toolbar. */
export async function pick(select: HostElement, option: string): Promise<void> {
    await fire(select, 'click', { detail: 1 })
    const found = select
        .parentNode!.findAll(
            (element) => element.getAttribute('role') === 'option',
        )
        .find(({ textContent }) => textContent === option)
    if (found === undefined) throw new Error(`No option "${option}"`)
    await fire(found, 'click', { detail: 1 })
}

export function byTag(element: HostElement, tag: string) {
    return element.findAll(({ tagName }) => tagName === tag)
}
export function byText(element: HostElement, text: string) {
    const button = byTag(element, 'BUTTON').find(
        ({ textContent }) => textContent === text,
    )
    if (button === undefined) throw new Error(`No button "${text}"`)
    return button
}
