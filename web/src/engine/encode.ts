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
import {
    Assets,
    isAttachmentSource,
    isImageSource,
    isSvgSource,
    sourceMessages,
} from './assets.ts'
import { utf8Encoder } from './bytes.ts'
import { ColumnarChannel, type DataColumn, encodeDataTable } from './channel.ts'
import { engineError } from './errors.ts'
import type { EncodedDocument } from './Types/backend.ts'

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
                    sourceMessages.attachment,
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
                sourceMessages.letterhead,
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
        if (nodes === undefined) return undefined
        let mapped: Node[] | undefined
        for (let index = 0; index < nodes.length; index += 1) {
            const item = nodes[index] as NodeInput
            this.#path.push(index)
            const result = this.#node(item)
            this.#path.pop()
            if (mapped === undefined && !Object.is(result, item)) {
                mapped = nodes.slice(0, index) as unknown as Node[]
            }
            mapped?.push(result)
        }
        return mapped ?? (nodes as unknown as Node[])
    }

    #node(node: NodeInput): Node {
        switch (node.t) {
            case 'image': {
                const { src, ...rest } = node
                if (!isImageSource(src)) {
                    throw engineError(
                        'INVALID_DOCUMENT',
                        sourceMessages.image,
                        `${this.#pathText()}.src`,
                    )
                }
                return { ...rest, asset: this.#assetRegistry.index(src) }
            }
            case 'svg': {
                const { src, ...rest } = node
                if (!isSvgSource(src)) {
                    throw engineError(
                        'INVALID_DOCUMENT',
                        sourceMessages.svg,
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
        let mappedRows: TableChild[] | undefined
        for (let rowIndex = 0; rowIndex < rows.length; rowIndex += 1) {
            const row = rows[rowIndex] as NonNullable<
                TableNodeInput['children']
            >[number]
            this.#path.push(rowIndex)
            const rowCells = row.children
            let mappedCells: RowChild[] | undefined
            if (rowCells !== undefined) {
                for (
                    let cellIndex = 0;
                    cellIndex < rowCells.length;
                    cellIndex += 1
                ) {
                    const cell = rowCells[cellIndex] as NonNullable<
                        typeof rowCells
                    >[number]
                    this.#path.push(cellIndex)
                    const children = this.#nodes(cell.children)
                    this.#path.pop()
                    const encodedCell = (
                        children === cell.children
                            ? cell
                            : { ...cell, children }
                    ) as RowChild
                    if (
                        mappedCells === undefined &&
                        !Object.is(encodedCell, cell)
                    ) {
                        mappedCells = rowCells.slice(
                            0,
                            cellIndex,
                        ) as unknown as RowChild[]
                    }
                    mappedCells?.push(encodedCell)
                }
            }
            this.#path.pop()
            const encodedRow = (
                mappedCells === undefined
                    ? row
                    : { ...row, children: mappedCells }
            ) as TableChild
            if (mappedRows === undefined && !Object.is(encodedRow, row)) {
                mappedRows = rows.slice(0, rowIndex) as unknown as TableChild[]
            }
            mappedRows?.push(encodedRow)
        }
        return mappedRows ?? (rows as unknown as TableChild[])
    }

    #pathText(): string {
        return this.#path.reduce(
            (path, index) => `${path}.children[${index}]`,
            this.#root,
        )
    }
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
    return { json: JSON.stringify(encoded), assets: encoder.buffers }
}

const MAX_SCRATCH_IR_BYTES = 128 * 1024
let scratchIr: Uint8Array | undefined
let scratchIrInUse = false

/**
 * Encodes `json` into a reusable scratch view when it fits within the bounded
 * buffer and no outer call is currently borrowing it. Only safe for callers
 * that consume or copy the bytes synchronously before returning.
 */
function encodeBorrowedUtf8(json: string): {
    bytes: Uint8Array
    release: () => void
} {
    const worstCase = json.length * 3
    if (scratchIrInUse || worstCase > MAX_SCRATCH_IR_BYTES) {
        return { bytes: utf8Encoder().encode(json), release: noop }
    }
    if (scratchIr === undefined || scratchIr.byteLength < worstCase) {
        // Round up to a power-of-two capacity bounded by MAX_SCRATCH_IR_BYTES.
        let capacity = 16 * 1024
        while (capacity < worstCase) capacity *= 2
        scratchIr = new Uint8Array(Math.min(capacity, MAX_SCRATCH_IR_BYTES))
    }
    scratchIrInUse = true
    const { written } = utf8Encoder().encodeInto(json, scratchIr)
    return {
        bytes: scratchIr.subarray(0, written),
        release: releaseScratchIr,
    }
}

const noop = (): void => undefined
const releaseScratchIr = (): void => {
    scratchIrInUse = false
}

function documentBytes(
    json: string,
    assets: Uint8Array[],
    transfer: ArrayBuffer[] | undefined,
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
    return documentBytes(json, assets, transfer)
}

/**
 * Encodes IR for a synchronous consumer (the native binding copies input bytes
 * before returning its promise) without allocating a fresh ArrayBuffer for
 * small-to-medium documents.
 */
export function withEncodedDocument<R>(
    document: DocumentInput,
    consume: (encoded: EncodedDocument) => R,
): R {
    const { json, assets } = encodeJson(document, undefined)
    const { bytes: ir, release } = encodeBorrowedUtf8(json)
    try {
        return consume({ ir, assets })
    } finally {
        release()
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
    return () => documentBytes(json, assets, transfer)
}
