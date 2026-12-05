// Encodes a document for the engine (D-06): the structure as UTF-8 JSON, and
// image bytes, SVG markup, letterhead PDFs and attachments as separate asset
// buffers that the JSON references by index. The cells of data-driven tables go into the
// columnar channel, three more asset buffers (`channel.ts`). Subtrees without
// either are passed to JSON.stringify unchanged, so documents without assets
// cost no copy beyond the page objects.
import type {
    Attachment,
    Letterhead,
    Node,
    Page,
    PageVariant,
    RowChild,
    TableChild,
} from '../ir/ir.generated.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type {
    AttachmentInput,
    DocumentInput,
    LetterheadInput,
    NodeInput,
    PageInput,
    PageVariantInput,
    TableColumnInput,
    TableNodeInput,
} from '../ir/Types/input.ts'
import { IR_VERSION } from '../ir/version.ts'
import { Assets, isAttachmentSource, isImageSource } from './assets.ts'
import { ColumnarChannel, type DataColumn, encodeDataTable } from './channel.ts'
import { engineError } from './errors.ts'
import type { EncodedDocument } from './Types/backend.ts'

let utf8: TextEncoder | undefined

class DocumentEncoder {
    #assets: Assets | undefined
    #channel: ColumnarChannel | undefined
    /** IR path of the page, header or footer being encoded. */
    #root = 'pages[0]'
    /** Child indices of the node being encoded below `#root`. */
    #path: number[] = []

    constructor(private readonly transfer?: ArrayBuffer[]) {}

    get #assetRegistry(): Assets {
        return (this.#assets ??= new Assets(this.transfer))
    }

    get buffers(): Uint8Array[] {
        return this.#assets?.buffers ?? []
    }

    finishChannel() {
        return this.#channel?.finish((buffer) =>
            this.#assetRegistry.pushOwned(buffer),
        )
    }

    pages(pages: readonly PageInput[]): Page[] {
        const mapped: Page[] = []
        for (let index = 0; index < pages.length; index++) {
            mapped.push(
                this.#page(pages[index] as PageInput, `pages[${index}]`),
            )
        }
        return mapped
    }

    #page(page: PageInput, root: string): Page {
        const { letterhead, ...rest } = page
        const result: Record<string, unknown> = rest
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
        for (const key of pageVariantNames) {
            const variant = page[key]
            if (variant !== undefined) {
                result[key] = this.#variant(variant, `${root}.${key}`)
            }
        }
        return result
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

    attachments(attachments: readonly AttachmentInput[]): Attachment[] {
        return attachments.map(({ src, ...fields }, index) => {
            if (!isAttachmentSource(src)) {
                throw engineError(
                    'INVALID_DOCUMENT',
                    "attachment src must be the file's bytes (Uint8Array or ArrayBuffer) or a string",
                    `attachments[${index}].src`,
                )
            }
            return { asset: this.#assetRegistry.attachment(src), ...fields }
        })
    }

    #letterhead(letterhead: LetterheadInput, path: string): Letterhead {
        const { src, ...position } = letterhead
        if (!isImageSource(src)) {
            throw engineError(
                'INVALID_DOCUMENT',
                'letterhead src must be the bytes of a PDF file (Uint8Array or ArrayBuffer)',
                `${path}.src`,
            )
        }
        return { ...position, asset: this.#assetRegistry.index(src) }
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

    #nodes(nodes: readonly NodeInput[] | undefined): Node[] | undefined {
        return nodes === undefined
            ? undefined
            : this.#list(nodes, (node) => this.#node(node))
    }

    #node(node: NodeInput): Node {
        switch (node.t) {
            case 'image': {
                const { src, ...rest } = node
                if (!isImageSource(src)) {
                    throw engineError(
                        'INVALID_DOCUMENT',
                        'image src must be the image bytes (Uint8Array or ArrayBuffer); read files or fetch URLs before rendering',
                        `${this.#pathText()}.src`,
                    )
                }
                return { ...rest, asset: this.#assetRegistry.index(src) }
            }
            case 'svg': {
                const { src, ...rest } = node
                if (typeof src !== 'string' && !isImageSource(src)) {
                    throw engineError(
                        'INVALID_DOCUMENT',
                        'svg src must be SVG markup (a string) or the bytes of an SVG file (Uint8Array or ArrayBuffer)',
                        `${this.#pathText()}.src`,
                    )
                }
                return { ...rest, asset: this.#assetRegistry.index(src) }
            }
            case 'view': {
                const children = this.#nodes(node.children)
                return children === node.children
                    ? (node as Node)
                    : { ...node, children }
            }
            case 'table': {
                if (node.data !== undefined) return this.#dataTable(node)
                // Element tables have no custom cells.
                const rows = this.#rows(node.children)
                return (
                    rows === node.children ? node : { ...node, children: rows }
                ) as Node
            }
            default:
                return node
        }
    }

    /**
     * A data-driven table: its rows' cells go into the channel, column by
     * column; the JSON keeps the row count and each column's cell range.
     * Element rows and custom cells stay in the JSON.
     */
    #dataTable({
        data,
        columns = [],
        children,
        ...rest
    }: { t: 'table' } & TableNodeInput): Node {
        const path = this.#pathText()
        const withCells = columns.map(
            ({ cells, ...column }, index): DataColumn =>
                cells === undefined
                    ? column
                    : {
                          ...column,
                          cells: this.#customCells(
                              cells,
                              `${path}.columns[${index}].cells`,
                          ),
                      },
        )
        const encoded = encodeDataTable(
            data,
            withCells,
            (this.#channel ??= new ColumnarChannel()),
            path,
        )
        // `rest` keeps `t` as the first key.
        const rows = this.#rows(children)
        return rows === undefined
            ? { ...rest, ...encoded }
            : { ...rest, ...encoded, children: rows }
    }

    /** The custom cells of a data table column, at `path`. */
    #customCells(
        cells: NonNullable<TableColumnInput['cells']>,
        path: string,
    ): RowChild[] {
        return cells.map((cell, index) => {
            const children = this.#at(`${path}[${index}]`, () =>
                this.#nodes(cell.children),
            )
            return children === cell.children
                ? (cell as RowChild)
                : { ...cell, children }
        })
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
        for (let index = 0; index < items.length; index++) {
            const item = items[index] as I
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

type DocumentOutput<T> = (
    json: string,
    assets: Uint8Array[],
    transfer: ArrayBuffer[] | undefined,
) => T

/** Encodes IR with asset indices. Only encoder-owned bytes are transferable. */
export function encodeDocument(
    document: DocumentInput,
    transfer?: ArrayBuffer[],
): EncodedDocument
export function encodeDocument<T>(
    document: DocumentInput,
    transfer: ArrayBuffer[],
    output: DocumentOutput<T>,
): T
export function encodeDocument(
    document: DocumentInput,
    transfer?: ArrayBuffer[],
    output: DocumentOutput<unknown> = documentBytes,
): unknown {
    const encoder = new DocumentEncoder(transfer)
    const pages = encoder.pages(document.pages)
    const channel = encoder.finishChannel()
    const encoded: Record<string, unknown> = {
        ...document,
        v: document.v ?? IR_VERSION,
        pages,
    }
    if (channel !== undefined) encoded.channel = channel
    if (document.attachments !== undefined) {
        encoded.attachments = encoder.attachments(document.attachments)
    }
    return output(JSON.stringify(encoded), encoder.buffers, transfer)
}

function documentBytes(
    json: string,
    assets: Uint8Array[],
    transfer: ArrayBuffer[] | undefined,
): EncodedDocument {
    const ir = (utf8 ??= new TextEncoder()).encode(json)
    transfer?.push(ir.buffer)
    return { ir, assets }
}

/**
 * Takes the same snapshot as encodeDocument, including caller getters and
 * validation. The worker only needs the UTF-8 IR buffer when it can post it.
 */
export function prepareDocumentEncoding(
    document: DocumentInput,
    transfer: ArrayBuffer[],
): () => EncodedDocument {
    return encodeDocument(
        document,
        transfer,
        (json, assets) => () => documentBytes(json, assets, transfer),
    )
}
