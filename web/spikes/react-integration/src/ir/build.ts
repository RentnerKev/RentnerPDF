import type { HostTag } from '../model/host.ts'
import type { IrChild, IrDocument, IrNode, IrPage } from '../model/ir.ts'
import type { Style } from '../model/style.ts'
import type { TableColumn } from '../model/table.ts'
import type { RenderRegistry } from './registry.ts'

/** A finished page; only valid as a child of `Document`. */
export class PageItem {
    constructor(readonly page: IrPage) {}
}

/** A finished document; only valid as the render root. */
export class DocumentItem {
    constructor(readonly document: Omit<IrDocument, 'data' | 'assets'>) {}
}

/** Output of resolving a subtree: IR children, pages or the document. */
export type Built = IrChild | PageItem | DocumentItem

/** Appends a resolved item, merging adjacent strings like React's text. */
export function appendBuilt(out: unknown[], item: Built): void {
    const last = out.length - 1
    if (typeof item === 'string' && typeof out[last] === 'string') {
        out[last] = (out[last] as string) + item
        return
    }
    out.push(item)
}

/** Props of every host component, read without per-component types. */
interface HostInputProps {
    readonly className?: string
    readonly style?: Style
    readonly id?: string
    readonly role?: string
    readonly title?: string
    readonly lang?: string
    readonly author?: string
    readonly size?: string
    readonly orientation?: string
    readonly src?: Uint8Array
    readonly alt?: string
    readonly columns?: readonly TableColumn<object>[]
    readonly data?: readonly object[]
    readonly repeatHeader?: boolean
    readonly header?: unknown
    readonly colSpan?: number
}

function irChildren(children: Built[], tag: HostTag): IrChild[] {
    for (const child of children) {
        if (child instanceof PageItem || child instanceof DocumentItem) {
            throw new TypeError(
                `<${child instanceof PageItem ? 'Page' : 'Document'}> cannot be nested inside <${tag}>`,
            )
        }
    }
    return children as IrChild[]
}

function box(node: IrNode | IrPage, props: HostInputProps): void {
    if (props.className !== undefined) node.cls = props.className
    if (props.style !== undefined) node.style = props.style
    if (props.id !== undefined) node.id = props.id
}

/**
 * Builds the IR for one host element from its props and resolved children.
 * Shared by the own runtime (A) and the element walker (B). The JS side does
 * no validation; Rust normalizes and validates the result.
 */
export function buildHost(
    tag: HostTag,
    props: HostInputProps,
    children: Built[],
    slots: { header?: Built[]; footer?: Built[] },
    registry: RenderRegistry,
): Built {
    switch (tag) {
        case 'document': {
            const pages: IrPage[] = []
            for (const child of children) {
                if (child instanceof PageItem) pages.push(child.page)
                else if (typeof child !== 'string' || child.trim() !== '') {
                    throw new TypeError(
                        '<Document> accepts only <Page> children',
                    )
                }
            }
            const meta: IrDocument['meta'] = {}
            if (props.title !== undefined) meta.title = props.title
            if (props.lang !== undefined) meta.lang = props.lang
            if (props.author !== undefined) meta.author = props.author
            return new DocumentItem({ v: 1, meta, pages })
        }
        case 'page': {
            const page: IrPage = { c: [] }
            if (props.size !== undefined) page.size = props.size
            if (props.orientation !== undefined)
                page.orientation = props.orientation
            box(page, props)
            if (slots.header) page.header = irChildren(slots.header, tag)
            if (slots.footer) page.footer = irChildren(slots.footer, tag)
            page.c = irChildren(children, tag)
            return new PageItem(page)
        }
        default: {
            const node: IrNode = { t: tag }
            box(node, props)
            if (props.role !== undefined) node.role = props.role
            if (tag === 'image') {
                if (props.src === undefined) {
                    throw new TypeError('<Image> needs `src` bytes')
                }
                node.asset = registry.asset(props.src)
                if (props.alt !== undefined) node.alt = props.alt
            } else if (tag === 'table') {
                const columns = props.columns ?? []
                node.columns = columns
                if (props.data !== undefined) {
                    node.data = registry.dataSet(props.data, columns)
                }
                if (props.repeatHeader) node.repeatHeader = true
            } else if (tag === 'row') {
                if (props.header === true) node.header = true
            } else if (tag === 'cell') {
                if (props.colSpan !== undefined) node.colSpan = props.colSpan
            }
            if (children.length > 0) node.c = irChildren(children, tag)
            return node
        }
    }
}

/** Assembles the final IR document from the root result. */
export function finishDocument(
    root: Built[],
    registry: RenderRegistry,
): IrDocument {
    const documents = root.filter((item) => item instanceof DocumentItem)
    if (documents.length !== 1 || root.length !== 1) {
        throw new TypeError('The render root must be exactly one <Document>')
    }
    const { document } = documents[0] as DocumentItem
    return {
        ...document,
        data: registry.data,
        assets: registry.assetTable,
    }
}
