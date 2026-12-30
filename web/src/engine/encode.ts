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
    BackgroundSource,
    CellNodeInput,
    DocumentInput,
    LetterheadInput,
    NodeInput,
    PageInput,
    PageVariantInput,
    TableColumnInput,
    TableNodeInput,
} from '../ir/Types/input.types.ts'
import { IR_VERSION } from '../ir/version.ts'
import {
    Assets,
    isAttachmentSource,
    isFileBytes,
    sourceMessages,
} from './assets.ts'
import { utf8Encoder } from './bytes.ts'
import { ColumnarChannel, encodeDataTable } from './channel.ts'
import { engineError } from './errors.ts'
import type { EncodedDocument } from './Types/backend.types.ts'
import type { DataColumn } from './Types/channel.types.ts'

const regionSlots = ['header', 'footer'] as const

/**
 * A value that callers without type checks can leave out of a list. It is
 * passed on as it is: the engine reports it with its path.
 */
type Unchecked<T> = T | null | undefined

/** Makes the errors for a wrong value at `path`. */
function invalidAt(path: string): (message: string) => Error {
    return (message) => engineError('INVALID_DOCUMENT', message, path)
}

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
            const page = pages[index] as Unchecked<PageInput>
            mapped.push((page && this.#page(page, `pages[${index}]`)) as Page)
        }
        return mapped
    }

    #page(page: PageInput, root: string): Page {
        const result: Record<string, unknown> = { ...page }
        if (page.background !== undefined) {
            result.background = this.#background(page.background, root)
        }
        const children = this.#at(root, () => this.#nodes(page.children))
        if (children) result.children = children
        if (page.letterhead) {
            result.letterhead = this.#letterhead(
                page.letterhead,
                `${root}.letterhead`,
            )
        }
        for (const slot of regionSlots) {
            const node = page[slot]
            if (node) {
                result[slot] = this.#at(`${root}.${slot}`, () =>
                    this.#node(node),
                )
            }
        }
        for (const key of pageVariantNames) {
            const variant = page[key]
            if (variant) {
                result[key] = this.#variant(variant, `${root}.${key}`)
            }
        }
        return result
    }

    #variant(variant: PageVariantInput, root: string): PageVariant {
        const result: PageVariant = {}
        for (const slot of regionSlots) {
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
            const invalid = invalidAt(`attachments[${index}].src`)
            const assets = this.#assetRegistry
            const content = assets.read(src, 'attachment src', invalid)
            if (!isAttachmentSource(content))
                throw invalid(sourceMessages.attachment)
            return { asset: assets.attachment(content), ...fields }
        })
    }

    #letterhead(letterhead: LetterheadInput, path: string): Letterhead {
        const { src, ...position } = letterhead
        const invalid = invalidAt(`${path}.src`)
        const assets = this.#assetRegistry
        const pdf = assets.read(src, 'letterhead src', invalid)
        if (!isFileBytes(pdf)) throw invalid(sourceMessages.letterhead)
        return { ...position, asset: assets.index(pdf) }
    }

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
        return nodes && this.#list(nodes, (node) => this.#node(node))
    }

    // A method of its own: its callback would cost every call of `#node` a scope.
    #picture(node: Extract<NodeInput, { t: 'image' | 'svg' }>): Node {
        const { src, ...rest } = node
        const asset = this.#assetRegistry.picture(node.t, src, (message) =>
            engineError('INVALID_DOCUMENT', message, `${this.#pathText()}.src`),
        )
        return { ...rest, asset }
    }

    #background(source: BackgroundSource, path: string): number {
        return this.#assetRegistry.picture('background', source, (message) =>
            engineError('INVALID_DOCUMENT', message, `${path}.background`),
        )
    }

    /** `node` with its encoded children, and the index of its background. */
    #boxed(
        node: {
            background?: BackgroundSource
            children?: readonly unknown[]
        },
        encode: () => readonly unknown[] | undefined,
    ): object {
        const { background } = node
        const asset =
            background === undefined
                ? undefined
                : this.#background(background, this.#pathText())
        const children = encode()
        if (asset === undefined && children === node.children) return node
        const result: Record<string, unknown> = { ...node, children }
        if (asset !== undefined) result.background = asset
        return result
    }

    #node(node: NodeInput): Node {
        switch (node.t) {
            case 'image':
            case 'svg':
                return this.#picture(node)
            case 'view':
                return this.#boxed(node, () =>
                    this.#nodes(node.children),
                ) as Node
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
        return cells.map((cell, index) =>
            this.#at(`${path}[${index}]`, () => this.#cell(cell)),
        )
    }

    #cell(cell: { t: 'cell' } & CellNodeInput): RowChild {
        return this.#boxed(cell, () => this.#nodes(cell.children)) as RowChild
    }

    #rows(rows: TableNodeInput['children']): TableChild[] | undefined {
        return (
            rows &&
            this.#list(
                rows,
                (row) =>
                    this.#boxed(
                        row,
                        () =>
                            row.children &&
                            this.#list(row.children, (cell) =>
                                this.#cell(cell),
                            ),
                    ) as TableChild,
            )
        )
    }

    #list<I, O>(items: readonly I[], map: (item: I) => O): O[] {
        let mapped: O[] | undefined
        const path = this.#path
        for (let index = 0; index < items.length; index++) {
            const item = items[index] as Unchecked<I>
            path.push(index)
            const result = (item && map(item)) as O
            path.pop()
            if (mapped === undefined && !Object.is(result, item)) {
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

/** A `null` value in JSON; NaN and ±Infinity are written as one too. */
const jsonNull = /[:,[]null/

/**
 * Rejects NaN and ±Infinity with their IR path. JSON writes them as
 * `null`, which the engine would report as a null the caller passed. Only
 * JSON with a `null` is walked again: valid IR has none outside page
 * variants.
 */
function assertFiniteNumbers(encoded: object, json: string): void {
    // `ull` first: few of its letters are in keys, many of `null` are.
    if (!json.includes('ull') || !jsonNull.test(json)) return
    const paths = new WeakMap<object, string>()
    JSON.stringify(encoded, function (this: object, key, value: unknown) {
        const parent = paths.get(this)
        const path = !parent
            ? key
            : Array.isArray(this)
              ? `${parent}[${key}]`
              : `${parent}.${key}`
        if (typeof value === 'number' && !Number.isFinite(value)) {
            throw engineError(
                'INVALID_DOCUMENT',
                `expected a finite number, got ${value}`,
                path,
            )
        }
        if (typeof value === 'object' && value !== null) paths.set(value, path)
        return value
    })
}

/** The IR JSON of a document and the asset buffers it references. */
function encodeJson(
    document: DocumentInput,
    transfer: ArrayBuffer[] | undefined,
): { json: string; assets: Uint8Array[] } {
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
    const json = JSON.stringify(encoded)
    assertFiniteNumbers(encoded, json)
    return { json, assets: encoder.buffers }
}

const MAX_SCRATCH_IR_BYTES = 1024 * 1024
let scratchIr: Uint8Array | undefined
let scratchIrInUse = false

function encodeBytes(
    json: string,
    assets: Uint8Array[],
    transfer?: ArrayBuffer[],
): EncodedDocument {
    const ir = utf8Encoder().encode(json)
    transfer?.push(ir.buffer)
    return { ir, assets }
}

/** Encodes IR with asset indices. Only encoder-owned bytes are transferable. */
export function encodeDocument(
    document: DocumentInput,
    transfer?: ArrayBuffer[],
): EncodedDocument {
    const { json, assets } = encodeJson(document, transfer)
    return encodeBytes(json, assets, transfer)
}

/**
 * Encodes IR for a synchronous consumer (the native binding copies input bytes
 * before returning its promise) without allocating a fresh ArrayBuffer for
 * small-to-medium documents.
 */
export function withEncodedDocument<R>(
    document: DocumentInput,
    consume: (encoded: EncodedDocument) => R,
    borrow = true,
): R {
    const { json, assets } = encodeJson(document, undefined)
    const enc = utf8Encoder()
    if (!borrow || scratchIrInUse || json.length > MAX_SCRATCH_IR_BYTES) {
        return consume({ ir: enc.encode(json), assets })
    }
    if (scratchIr === undefined || scratchIr.byteLength < json.length) {
        scratchIr = new Uint8Array(
            Math.min(MAX_SCRATCH_IR_BYTES, Math.max(65536, json.length * 2)),
        )
    }
    scratchIrInUse = true
    try {
        const { read, written } = enc.encodeInto(json, scratchIr)
        const ir =
            read === json.length
                ? scratchIr.subarray(0, written)
                : enc.encode(json)
        return consume({ ir, assets })
    } finally {
        scratchIrInUse = false
    }
}

/**
 * Takes the same snapshot as encodeDocument, including caller getters and
 * validation. The worker only needs the UTF-8 IR buffer when it can post it.
 */
export function prepareDocumentEncoding(
    document: DocumentInput,
    transfer: ArrayBuffer[],
): () => EncodedDocument {
    const { json, assets } = encodeJson(document, transfer)
    return () => encodeBytes(json, assets, transfer)
}
