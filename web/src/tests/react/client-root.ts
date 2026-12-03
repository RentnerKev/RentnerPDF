import * as React from 'react'
import { createRoot, type Root } from 'react-dom/client'

class HostDocument extends EventTarget {
    readonly body = null

    createElement(name: string) {
        return new HostElement(name, this)
    }
}

export class HostElement extends EventTarget {
    readonly nodeType = 1
    readonly namespaceURI = 'http://www.w3.org/1999/xhtml'
    readonly tagName: string
    readonly children: HostElement[] = []
    textContent = ''
    readonly #attributes = new Map<string, string>()

    constructor(
        name: string,
        readonly ownerDocument: HostDocument,
    ) {
        super()
        this.tagName = name.toUpperCase()
    }

    appendChild(child: HostElement): void {
        this.children.push(child)
    }

    insertBefore(child: HostElement, before: HostElement): void {
        this.children.splice(this.children.indexOf(before), 0, child)
    }

    removeChild(child: HostElement): void {
        this.children.splice(this.children.indexOf(child), 1)
    }

    getAttribute(name: string): string | undefined {
        return this.#attributes.get(name)
    }

    setAttribute(name: string, value: string): void {
        this.#attributes.set(name, value)
    }

    removeAttribute(name: string): void {
        this.#attributes.delete(name)
    }
}

/** Mount ReactDOM against the DOM surface exercised by the preview. */
export async function withReactRoot(
    run: (root: Root, container: HostElement) => Promise<void>,
): Promise<void> {
    const ownerDocument = new HostDocument()
    const container = ownerDocument.createElement('div')
    const globals = {
        window: { document: ownerDocument, HTMLIFrameElement: HostElement },
        IS_REACT_ACT_ENVIRONMENT: true,
    }
    const previous = Object.entries(globals).map(([name, value]) => {
        const descriptor = Object.getOwnPropertyDescriptor(globalThis, name)
        Object.defineProperty(globalThis, name, { value, configurable: true })
        return { name, descriptor }
    })
    let root: Root | undefined
    try {
        root = createRoot(container as unknown as Element)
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
