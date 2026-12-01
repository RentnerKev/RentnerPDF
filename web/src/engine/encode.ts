// Encodes a document for the engine (D-06): the structure as UTF-8 JSON, and
// image bytes, SVG markup and letterhead PDFs as separate asset buffers that
// the JSON references by index. The cells of data-driven tables go into the
// columnar channel, three more asset buffers (`channel.ts`). Subtrees without
// either are passed to JSON.stringify unchanged, so documents without assets
// cost no copy beyond the page objects.
import type {
    Letterhead,
    Node,
    Page,
    PageVariant,
    RowChild,
    TableChild,
    TableColumn,
} from '../ir/ir.generated.ts'
import type {
    DocumentInput,
    ImageSource,
    LetterheadInput,
    NodeInput,
    PageInput,
    PageVariantInput,
    SvgSource,
    TableNodeInput,
} from '../ir/Types/input.ts'
import { IR_VERSION } from '../ir/version.ts'
import { ColumnarChannel } from './channel.ts'
import type { EncodedDocument } from './Types/backend.ts'

const utf8 = new TextEncoder()

const isImageSource = (value: unknown): value is ImageSource =>
    value instanceof Uint8Array || value instanceof ArrayBuffer

/**
 * Collects asset buffers; the same buffer object, or the same SVG string,
 * gets one index.
 */
class Assets {
    readonly buffers: Uint8Array[] = []
    readonly #indices = new Map<SvgSource, number>()

    index(source: SvgSource): number {
        let index = this.#indices.get(source)
        if (index === undefined) {
            index = this.buffers.length
            this.buffers.push(
                typeof source === 'string'
                    ? utf8.encode(source)
                    : source instanceof Uint8Array
                      ? source
                      : new Uint8Array(source),
            )
            this.#indices.set(source, index)
        }
        return index
    }

    /** Adds a buffer that no other node shares; returns its index. */
    push(buffer: Uint8Array): number {
        this.buffers.push(buffer)
        return this.buffers.length - 1
    }
}

const variantNames = ['first', 'odd', 'even', 'last'] as const

class DocumentEncoder {
    readonly assets = new Assets()
    readonly channel = new ColumnarChannel()
    /** IR path of the page, header or footer being encoded. */
    #root = 'pages[0]'
    /** Child indices of the node being encoded below `#root`. */
    #path: number[] = []

    pages(pages: readonly PageInput[]): Page[] {
        const mapped: Page[] = []
        for (const [index, page] of pages.entries()) {
            mapped.push(this.#page(page, `pages[${index}]`))
        }
        return mapped
    }

    #page(page: PageInput, root: string): Page {
        const { letterhead, ...rest } = page
        const result: Record<string, unknown> = { ...rest }
        const children = this.#at(root, () => this.#nodes(page.children))
        if (children !== undefined) result.children = children
        if (letterhead !== undefined) {
            result.letterhead = this.#letterhead(
                letterhead,
                `${root}.letterhead`,
            )
        }
        for (const slot of ['header', 'footer'] as const) {
            const node = page[slot]
            if (node !== undefined) {
                result[slot] = this.#at(`${root}.${slot}`, () =>
                    this.#node(node),
                )
            }
        }
        for (const key of variantNames) {
            const variant = page[key]
            if (variant !== undefined) {
                result[key] = this.#variant(variant, `${root}.${key}`)
            }
        }
        return result as Page
    }

    #variant(variant: PageVariantInput, root: string): PageVariant {
        const result: PageVariant = {}
        for (const slot of ['header', 'footer'] as const) {
            const node = variant[slot]
            if (node === null) result[slot] = null
            else if (node !== undefined) {
                result[slot] = this.#at(`${root}.${slot}`, () =>
                    this.#node(node),
                )
            }
        }
        if (variant.letterhead === null) result.letterhead = null
        else if (variant.letterhead !== undefined) {
            result.letterhead = this.#letterhead(
                variant.letterhead,
                `${root}.letterhead`,
            )
        }
        return result
    }

    #letterhead(letterhead: LetterheadInput, path: string): Letterhead {
        const { src, ...position } = letterhead
        if (!isImageSource(src)) {
            throw new Error(
                `INVALID_DOCUMENT: letterhead src must be the bytes of a PDF file (Uint8Array or ArrayBuffer) (at ${path}.src)`,
            )
        }
        return { ...position, asset: this.assets.index(src) }
    }

    /** Runs `encode` with `root` as the IR path of the current node. */
    #at<T>(root: string, encode: () => T): T {
        const [savedRoot, savedPath] = [this.#root, this.#path]
        this.#root = root
        this.#path = []
        try {
            return encode()
        } finally {
            this.#root = savedRoot
            this.#path = savedPath
        }
    }

    #nodes(nodes: NodeInput[] | undefined): Node[] | undefined {
        return nodes === undefined
            ? undefined
            : this.#list(nodes, (node) => this.#node(node))
    }

    #node(node: NodeInput): Node {
        switch (node.t) {
            case 'image': {
                const { src, ...rest } = node
                if (!isImageSource(src)) {
                    // The engine's error format, so the JSX source is added.
                    throw new Error(
                        `INVALID_DOCUMENT: image src must be the image bytes (Uint8Array or ArrayBuffer); read files or fetch URLs before rendering (at ${this.#pathText()}.src)`,
                    )
                }
                return { ...rest, asset: this.assets.index(src) }
            }
            case 'svg': {
                const { src, ...rest } = node
                if (typeof src !== 'string' && !isImageSource(src)) {
                    throw new Error(
                        `INVALID_DOCUMENT: svg src must be SVG markup (a string) or the bytes of an SVG file (Uint8Array or ArrayBuffer) (at ${this.#pathText()}.src)`,
                    )
                }
                return { ...rest, asset: this.assets.index(src) }
            }
            case 'view': {
                const children = this.#nodes(node.children)
                return children === node.children
                    ? (node as Node)
                    : { ...node, children }
            }
            case 'table': {
                if (node.data !== undefined) return this.#dataTable(node)
                const rows = this.#rows(node.children)
                return rows === node.children
                    ? (node as Node)
                    : { ...node, children: rows }
            }
            default:
                return node
        }
    }

    /**
     * A data-driven table: its rows' cells go into the channel, column by
     * column; the JSON keeps the row count and each column's cell range.
     */
    #dataTable({
        data,
        columns = [],
        ...rest
    }: { t: 'table' } & TableNodeInput): Node {
        const path = this.#pathText()
        if (!Array.isArray(data)) {
            throw new Error(
                `INVALID_DOCUMENT: table data must be an array of row objects (at ${path}.data)`,
            )
        }
        const encoded = columns.map((column, index): TableColumn => {
            const { key } = column
            if (typeof key !== 'string') {
                throw new Error(
                    `INVALID_DOCUMENT: a column of a data table needs the \`key\` of the row property it shows (at ${path}.columns[${index}].key)`,
                )
            }
            return column.format !== undefined || column.sum === true
                ? { ...column, values: this.channel.values(data, key, path) }
                : { ...column, text: this.channel.text(data, key, path) }
        })
        // `rest` keeps `t` as the first key; element rows are not allowed
        // here and the engine rejects them.
        return { ...rest, rows: data.length, columns: encoded } as Node
    }

    #rows(rows: TableNodeInput['children']): TableChild[] | undefined {
        if (rows === undefined) return undefined
        return this.#list(rows, (row) => {
            const cells =
                row.children === undefined
                    ? undefined
                    : this.#list(row.children, (cell) => {
                          const children = this.#nodes(cell.children)
                          return children === cell.children
                              ? (cell as RowChild)
                              : { ...cell, children }
                      })
            return cells === row.children
                ? (row as TableChild)
                : { ...row, children: cells }
        })
    }

    /**
     * Maps `items` with their index on the path; returns `items` itself
     * when every item maps to itself.
     */
    #list<I, O>(items: readonly I[], map: (item: I) => O): O[] {
        let mapped: O[] | undefined
        for (const [index, item] of items.entries()) {
            this.#path.push(index)
            const result = map(item)
            this.#path.pop()
            if (mapped === undefined && !Object.is(result, item)) {
                // The first changed item: earlier ones mapped to themselves.
                mapped = items.slice(0, index) as unknown as O[]
            }
            mapped?.push(result)
        }
        return mapped ?? (items as unknown as O[])
    }

    #pathText(): string {
        return this.#path.reduce(
            (path, index) => `${path}.children[${index}]`,
            this.#root,
        )
    }
}

/**
 * Encodes `document` for a backend: IR JSON with `asset` indices and the
 * image bytes and SVG markup in index order. A buffer or SVG string used by
 * several nodes is sent once.
 */
export function encodeDocument(document: DocumentInput): EncodedDocument {
    const encoder = new DocumentEncoder()
    const pages = encoder.pages(document.pages)
    const channel = encoder.channel.finish((buffer) =>
        encoder.assets.push(buffer),
    )
    const json = JSON.stringify(
        channel === undefined
            ? { ...document, v: document.v ?? IR_VERSION, pages }
            : { ...document, v: document.v ?? IR_VERSION, pages, channel },
    )
    return { ir: utf8.encode(json), assets: encoder.assets.buffers }
}
