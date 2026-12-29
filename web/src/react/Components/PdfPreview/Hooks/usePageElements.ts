import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { LiveDocument } from '../../../../preview/document.ts'
import { elementAt, elementLabel } from '../../../../preview/elements.ts'
import type { PageElement } from '../../../../preview/Types/draw-list.types.ts'
import type { PdfPreviewElement } from '../Types/live-preview.types.ts'
import type { ViewerPageOverlayProps } from '../../PdfViewer/Types/viewer.types.ts'

interface PagePointer {
    readonly type: string
    readonly clientX: number
    readonly clientY: number
    readonly defaultPrevented: boolean
    readonly target: { closest?(selector: string): unknown } | null
}

interface PageSheet {
    readonly style: { cursor: string }
    getBoundingClientRect(): {
        readonly left: number
        readonly top: number
        readonly width: number
        readonly height: number
    }
    addEventListener(
        type: 'click' | 'pointermove',
        handle: (event: PagePointer) => void,
    ): void
    removeEventListener(
        type: 'click' | 'pointermove',
        handle: (event: PagePointer) => void,
    ): void
}

interface ElementGroup {
    readonly parentElement: PageSheet | null
    readonly children: ArrayLike<{ focus(): void }>
}

const browser = globalThis as {
    getSelection?(): { readonly isCollapsed: boolean } | null
}

const controls = 'a, button, input, select, textarea'

function onPage(
    { shape: _shape, ...element }: PageElement,
    page: number,
): PdfPreviewElement {
    return { ...element, page }
}

/** The place on a page in points; the sheet can be turned. */
function pagePoint(
    sheet: PageSheet,
    { clientX, clientY }: PagePointer,
    { width, height }: { readonly width: number; readonly height: number },
    scale: number,
    rotation: number,
): readonly [x: number, y: number] {
    const box = sheet.getBoundingClientRect()
    const x = clientX - box.left - box.width / 2
    const y = clientY - box.top - box.height / 2
    const angle = (rotation * Math.PI) / 180
    const cos = Math.cos(angle)
    const sin = Math.sin(angle)
    return [
        (x * cos + y * sin) / scale + width / 2,
        (y * cos - x * sin) / scale + height / 2,
    ]
}

const keySteps: Readonly<
    Record<string, (index: number, count: number) => number>
> = {
    ArrowRight: (index) => index + 1,
    ArrowDown: (index) => index + 1,
    ArrowLeft: (index) => index - 1,
    ArrowUp: (index) => index - 1,
    Home: () => 0,
    End: (_, count) => count - 1,
}

const none: readonly PageElement[] = []

/** The elements of a page that a pointer, key or screen reader can reach. */
export function usePageElements(
    {
        document,
        index,
        scale,
        rotation,
        content,
    }: Omit<ViewerPageOverlayProps, 'part'>,
    onElement: ((element: PdfPreviewElement) => void) | undefined,
    unnamed: string,
) {
    const group = useRef<HTMLDivElement>(null)
    const [selected, setSelected] = useState(0)
    const current =
        document instanceof LiveDocument ? document.page(index) : undefined
    // A new revision can lack the page for a moment: its canvas still shows
    // the last one, and so do the elements.
    const [last, setLast] = useState(current)
    if (current !== undefined && current !== last) setLast(current)
    const page = current ?? last
    const elements = (onElement && page?.elements) ?? none
    const size = document.getPageSize(index)
    const labels = useMemo(
        () =>
            elements.map((element) => elementLabel(element, content, unnamed)),
        [elements, content, unnamed],
    )
    const active = Math.min(selected, Math.max(0, elements.length - 1))

    useEffect(() => {
        const root = group.current as unknown as ElementGroup | null
        const parent = root?.parentElement
        if (!parent || !onElement || elements.length === 0) return
        const sheet = parent
        const report = onElement
        function handlePointer(event: PagePointer) {
            const isControl = event.target?.closest?.(controls) != null
            const element = isControl
                ? undefined
                : elementAt(
                      elements,
                      ...pagePoint(sheet, event, size, scale, rotation),
                  )
            if (event.type === 'pointermove') {
                sheet.style.cursor = element === undefined ? '' : 'pointer'
                return
            }
            // The end of a text selection is no click on the text.
            const isSelecting = browser.getSelection?.()?.isCollapsed === false
            if (element === undefined || event.defaultPrevented || isSelecting)
                return
            report(onPage(element, index))
        }
        sheet.addEventListener('click', handlePointer)
        sheet.addEventListener('pointermove', handlePointer)
        return () => {
            sheet.style.cursor = ''
            sheet.removeEventListener('click', handlePointer)
            sheet.removeEventListener('pointermove', handlePointer)
        }
    }, [elements, index, onElement, rotation, scale, size])

    function handleKey(event: KeyboardEvent<HTMLElement>) {
        const step = keySteps[event.key]
        if (step === undefined || event.altKey || event.ctrlKey) return
        const next = step(active, elements.length)
        // The viewer's own keys scroll and turn pages.
        event.preventDefault()
        event.stopPropagation()
        if (next < 0 || next >= elements.length) return
        setSelected(next)
        const root = group.current as unknown as ElementGroup | null
        root?.children[next]?.focus()
    }

    return {
        state: {
            elements,
            labels,
            active,
            // Checkboxes and radio buttons; the page has the text of the others.
            choices: page?.fields.filter(({ type }) => type !== 'text') ?? [],
        },
        handler: {
            handleKey,
            handleFocus: setSelected,
            handleActivate: (element: PageElement) =>
                onElement?.(onPage(element, index)),
        },
        refs: { group },
    }
}
