import * as React from 'react'
import { createRoot, type Root } from 'react-dom/client'
import type { Context } from '../../preview/Types/canvas.types.ts'
import { FakeCanvas } from '../preview/fake-canvas.ts'

class HostDocument extends EventTarget {
    readonly body = null
    readonly fullscreenEnabled = true
    activeElement: HostElement | null = null
    fullscreenElement: HostElement | null = null

    createElement(name: string) {
        return new HostElement(name, this)
    }

    createElementNS(_namespace: string, name: string) {
        return this.createElement(name)
    }

    createTextNode(text: string) {
        return new HostText(text)
    }

    async exitFullscreen(): Promise<void> {
        this.fullscreenElement = null
        this.dispatchEvent(new Event('fullscreenchange'))
    }
}

/** The styles that React sets, custom properties among them. */
class HostStyle {
    [name: string]: unknown

    setProperty(name: string, value: string): void {
        this[name] = value
    }
}

class HostText {
    readonly nodeType = 3
    parentNode: HostElement | null = null

    constructor(public nodeValue: string) {}

    get textContent(): string {
        return this.nodeValue
    }
}

type HostNode = HostElement | HostText

export class HostElement extends EventTarget {
    readonly nodeType = 1
    readonly namespaceURI = 'http://www.w3.org/1999/xhtml'
    readonly tagName: string
    /** The kind of an input; the default of the browser is a text field. */
    type = 'text'
    readonly childNodes: HostNode[] = []
    parentNode: HostElement | null = null
    /** Every element starts at the size of the window and scrolls its content. */
    clientWidth = 800
    readonly clientHeight = 600
    readonly scrollWidth = 800
    scrollTop = 0
    scrollLeft = 0
    selected = false
    checked = false
    selectionStart = 0
    selectionEnd = 0
    /** The sizes of the images a canvas has shown. */
    readonly frames: { readonly width: number; readonly height: number }[] = []
    /** What a live preview has drawn on a canvas. */
    readonly drawing = new FakeCanvas()
    readonly style: Record<string, unknown> = new HostStyle()
    #value: string | undefined
    readonly #attributes = new Map<string, string>()

    constructor(
        name: string,
        readonly ownerDocument: HostDocument,
    ) {
        super()
        this.tagName = name.toUpperCase()
    }

    get nodeName(): string {
        return this.tagName
    }

    get parentElement(): HostElement | null {
        return this.parentNode
    }

    get children(): HostElement[] {
        return this.childNodes.filter((node) => node instanceof HostElement)
    }

    get firstChild(): HostNode | null {
        return this.childNodes[0] ?? null
    }

    get lastChild(): HostNode | null {
        return this.childNodes.at(-1) ?? null
    }

    get textContent(): string {
        return this.childNodes.map((node) => node.textContent).join('')
    }

    set textContent(text: string) {
        this.childNodes.length = 0
        if (text !== '') this.#attach(new HostText(text))
    }

    get value(): string {
        return this.#value ?? this.getAttribute('value') ?? ''
    }

    set value(value: string) {
        this.#value = value
    }

    get options(): HostElement[] {
        return this.findAll((element) => element.tagName === 'OPTION')
    }

    get selectedOptions(): HostElement[] {
        return this.options.filter((option) => option.selected)
    }

    get hidden(): boolean {
        return this.getAttribute('hidden') !== undefined
    }

    get offsetWidth(): number {
        return 10 * this.textContent.length
    }

    /** Moves a node to its new place, at the end without a next node. */
    #attach(child: HostNode, before?: HostNode): void {
        child.parentNode?.removeChild(child)
        child.parentNode = this
        const index =
            before === undefined
                ? this.childNodes.length
                : this.childNodes.indexOf(before)
        this.childNodes.splice(index, 0, child)
    }

    appendChild(child: HostElement): void {
        this.#attach(child)
    }

    insertBefore(child: HostNode, before: HostNode): void {
        this.#attach(child, before)
    }

    removeChild(child: HostNode): void {
        child.parentNode = null
        this.childNodes.splice(this.childNodes.indexOf(child), 1)
    }

    getAttribute(name: string): string | undefined {
        return this.#attributes.get(name)
    }

    setAttribute(name: string, value: string | number | boolean): void {
        this.#attributes.set(name, String(value))
    }

    removeAttribute(name: string): void {
        this.#attributes.delete(name)
    }

    /** Knows lists of tag names and of attributes with or without a value. */
    closest(selector: string): HostElement | null {
        const matches = selector.split(',').some((part) => {
            const [, tag, name, value] =
                /^(\w+)?(?:\[([\w-]+)(?:="(.*?)")?\])?/.exec(part.trim()) ?? []
            const attribute = name && this.getAttribute(name)
            return tag === undefined
                ? attribute !== undefined &&
                      (value === undefined || attribute === value)
                : tag.toUpperCase() === this.tagName
        })
        return matches ? this : (this.parentNode?.closest(selector) ?? null)
    }

    /** Knows `:focus-within` and one word in the value of an attribute. */
    matches(selector: string): boolean {
        if (selector === ':focus-within') {
            const { activeElement } = this.ownerDocument
            return (
                activeElement === this ||
                this.findAll((element) => element === activeElement).length > 0
            )
        }
        const [, name = '', word = ''] =
            /^\[([\w-]+)~="(.*?)"\]$/.exec(selector) ?? []
        return this.getAttribute(name)?.split(' ').includes(word) ?? false
    }

    querySelector(selector: string): HostElement | null {
        return this.findAll((element) => element.matches(selector))[0] ?? null
    }

    findAll(matches: (element: HostElement) => boolean): HostElement[] {
        return this.children.flatMap((child) => [
            ...(matches(child) ? [child] : []),
            ...child.findAll(matches),
        ])
    }

    /** React looks for the other radio buttons of a group. */
    querySelectorAll(): HostElement[] {
        return this.findAll((element) => element.type === 'radio')
    }

    focus(): void {
        this.ownerDocument.activeElement = this
    }

    /** The top of its tree, which finds elements by ID like a document. */
    getRootNode(): { getElementById(id: string): HostElement | null } {
        if (this.parentNode) return this.parentNode.getRootNode()
        return {
            getElementById: (id) =>
                this.findAll(
                    (element) => element.getAttribute('id') === id,
                )[0] ?? null,
        }
    }

    select(): void {}

    async requestFullscreen(): Promise<void> {
        this.ownerDocument.fullscreenElement = this
        this.ownerDocument.dispatchEvent(new Event('fullscreenchange'))
    }

    getContext(): Context {
        return Object.assign(this.drawing.getContext(), {
            canvas: this,
            putImageData: ({ width, height }: ImageData) =>
                void this.frames.push({ width, height }),
        })
    }

    getBoundingClientRect() {
        const pixels = (name: string) =>
            Number.parseFloat((this.style[name] as string | undefined) ?? '0')
        return {
            left: 0,
            top: 0,
            width: pixels('width'),
            height: pixels('height'),
        }
    }

    // React uses these for text fields where it was loaded without a window.
    attachEvent(): void {}
    detachEvent(): void {}

    /** Changes the value as the keyboard does, past React's own setter. */
    enter(value: string): void {
        this.#value = value
    }
}

/** The pixels of a page as the browser hands them to a canvas. */
class ImageData {
    constructor(
        readonly data: Uint8ClampedArray,
        readonly width: number,
        readonly height: number,
    ) {}
}

/** Sends an event from an element up to the root and lets React finish. */
export async function fire(
    target: HostElement,
    type: string,
    properties: Readonly<Record<string, unknown>> = {},
): Promise<Event> {
    const event = new Event(type, { bubbles: true, cancelable: true })
    for (const [name, value] of Object.entries({ ...properties, target }))
        Object.defineProperty(event, name, { value })
    await React.act(async () => {
        for (
            let node: HostElement | null = target;
            node !== null;
            node = node.parentNode
        )
            node.dispatchEvent(event)
    })
    return event
}

/** Replaces the text of a field or the choice of a select. */
export async function enter(target: HostElement, value: string): Promise<void> {
    await fire(target, 'focusin')
    target.enter(value)
    await fire(target, target.tagName === 'SELECT' ? 'change' : 'keyup', {
        key: 'Unidentified',
    })
}

/** Finds what a person would: elements by their accessible name. */
export function screenOf(container: HostElement) {
    function all(label: string): HostElement[] {
        return container.findAll(
            (element) => element.getAttribute('aria-label') === label,
        )
    }
    return {
        all,
        get: (label: string): HostElement => {
            const [element] = all(label)
            if (element === undefined) throw new Error(`No "${label}"`)
            return element
        },
        /** Waits for work that goes on after React is done. */
        until: async (condition: () => boolean): Promise<void> => {
            const end = performance.now() + 50_000
            while (!condition()) {
                if (performance.now() > end)
                    throw new Error('The viewer did not get there')
                // eslint-disable-next-line no-await-in-loop -- Waits for one condition.
                await React.act(async () => Bun.sleep(5))
            }
        },
    }
}

/** Mount ReactDOM against the DOM surface exercised by the preview and viewer. */
export async function withReactRoot(
    run: (root: Root, container: HostElement) => Promise<void>,
): Promise<void> {
    const ownerDocument = new HostDocument()
    const container = ownerDocument.createElement('div')
    const globals = {
        window: { document: ownerDocument, HTMLIFrameElement: HostElement },
        ImageData,
        IS_REACT_ACT_ENVIRONMENT: true,
    }
    const previous = Object.entries(globals).map(([name, value]) => {
        const descriptor = Object.getOwnPropertyDescriptor(globalThis, name)
        Object.defineProperty(globalThis, name, { value, configurable: true })
        return { name, descriptor }
    })
    let root: Root | undefined
    try {
        root = createRoot(container)
        await run(root, container)
    } finally {
        try {
            await React.act(() => root?.unmount())
        } finally {
            for (const { name, descriptor } of previous) {
                if (descriptor === undefined)
                    Reflect.deleteProperty(globalThis, name)
                else Object.defineProperty(globalThis, name, descriptor)
            }
        }
    }
}
