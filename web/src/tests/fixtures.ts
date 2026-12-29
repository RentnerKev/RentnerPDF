// Shared fixtures (`fixtures/`) for the TypeScript tests.
import { readFileSync } from 'node:fs'
import type { DataChannel } from '../engine/Types/channel.types.ts'
import type {
    DocumentInput,
    LetterheadInput,
    NodeInput,
    PageInput,
} from '../index.ts'
import type { TableColumn } from '../ir/ir.generated.ts'

const root = new URL('../../../fixtures/', import.meta.url)

/** A fixture file's bytes, by its path below `fixtures/`. */
export function fixture(path: string): Uint8Array {
    return new Uint8Array(readFileSync(new URL(path, root)))
}

/** The bundled Noto Sans Regular. */
export const notoSans = new Uint8Array(
    readFileSync(new URL('../fonts/NotoSans-Regular.ttf', import.meta.url)),
)

interface WireNode {
    readonly t: string
    readonly asset?: number
    /** The index of an asset here, the image itself in an input. */
    readonly background?: unknown
    readonly children?: readonly WireNode[]
    readonly rows?: number
    readonly columns?: readonly (Omit<TableColumn, 'cells'> & {
        key?: string
        cells?: readonly WireNode[]
    })[]
}

/** The cells of a document's columnar channel, read back from its buffers. */
interface ChannelCells {
    readonly text: (index: number) => string
    readonly value: (index: number) => number | null
}

function channelCells(
    channel: DataChannel | undefined,
    assets: readonly Uint8Array[],
): ChannelCells {
    function buffer(index: number | undefined): Uint8Array {
        return assets[index ?? -1] ?? new Uint8Array()
    }
    const text = new TextDecoder().decode(buffer(channel?.text))
    const endsBytes = buffer(channel?.ends)
    const ends = new DataView(
        endsBytes.buffer,
        endsBytes.byteOffset,
        endsBytes.byteLength,
    )
    const valuesBytes = buffer(channel?.values)
    const values = new DataView(
        valuesBytes.buffer,
        valuesBytes.byteOffset,
        valuesBytes.byteLength,
    )
    function end(index: number): number {
        return index < 0 ? 0 : ends.getUint32(index * 4, true)
    }
    return {
        text: (index) => text.slice(end(index - 1), end(index)),
        value: (index) => {
            const value = values.getFloat64(index * 8, true)
            return Number.isNaN(value) ? null : value
        },
    }
}

/**
 * A data table with its rows rebuilt from the channel as `data`; element
 * rows and custom cells get their sources.
 */
function withData(
    node: WireNode,
    assets: readonly Uint8Array[],
    cells: ChannelCells,
): NodeInput {
    const { rows = 0, columns = [], children, ...rest } = node
    const data = Array.from({ length: rows }, (_, row) => {
        const item: Record<string, string | number | null> = {}
        for (const { key, text, values } of columns) {
            if (key === undefined) continue
            if (text !== undefined) item[key] = cells.text(text.at + row)
            if (values !== undefined) item[key] = cells.value(values.at + row)
        }
        return item
    })
    const rowsWithSources = withSources(children, assets, cells)
    return {
        ...rest,
        columns: columns.map(({ text: _text, values: _values, ...column }) => {
            if (column.cells !== undefined) {
                // `column` is a copy; its custom cells get their sources.
                Object.assign(column, {
                    cells: withSources(column.cells, assets, cells),
                })
            }
            return column
        }),
        data,
        ...(rowsWithSources === undefined ? {} : { children: rowsWithSources }),
    } as NodeInput
}

interface WireVariant {
    header?: WireNode | NodeInput | null
    footer?: WireNode | NodeInput | null
    letterhead?: { asset?: number; page?: number } | LetterheadInput | null
}

/** A parsed wire page whose nodes and letterheads get their sources. */
type WirePage = Omit<
    PageInput,
    | 'background'
    | 'children'
    | 'header'
    | 'footer'
    | 'first'
    | 'odd'
    | 'even'
    | 'last'
> & {
    background?: number | Uint8Array
    children?: WireNode[] | NodeInput[]
    header?: WireNode | NodeInput
    footer?: WireNode | NodeInput
    first?: WireVariant
    odd?: WireVariant
    even?: WireVariant
    last?: WireVariant
}

function withSource(
    index: number | undefined,
    assets: readonly Uint8Array[],
): Uint8Array {
    const src = assets[index ?? -1]
    if (src === undefined) throw new Error(`missing asset ${index}`)
    return src
}

function withSources(
    nodes: readonly WireNode[] | undefined,
    assets: readonly Uint8Array[],
    cells: ChannelCells,
): NodeInput[] | undefined {
    return nodes?.map((node) => {
        if (node.t === 'image' || node.t === 'svg') {
            const { asset, ...rest } = node
            return { ...rest, src: withSource(asset, assets) } as NodeInput
        }
        if (node.t === 'table' && node.rows !== undefined) {
            return withData(node, assets, cells)
        }
        const children = withSources(node.children, assets, cells)
        return {
            ...node,
            ...(children === undefined ? {} : { children }),
            ...(typeof node.background === 'number'
                ? { background: withSource(node.background, assets) }
                : {}),
        } as NodeInput
    })
}

/**
 * An IR fixture (`<directory>/<name>.json`, `ir/` by default) as the
 * TypeScript API builds it: images, backgrounds and letterheads get the bytes listed in
 * `<directory>/<name>.assets.json` as `src`.
 */
export function fixtureDocument(name: string, directory = 'ir'): DocumentInput {
    const wire = JSON.parse(
        new TextDecoder().decode(fixture(`${directory}/${name}.json`)),
    ) as DocumentInput & { pages: WirePage[]; channel?: DataChannel }
    let assets: Uint8Array[] = []
    try {
        const paths = JSON.parse(
            new TextDecoder().decode(
                fixture(`${directory}/${name}.assets.json`),
            ),
        ) as string[]
        assets = paths.map(fixture)
    } catch {
        // A fixture without images has no asset list.
    }
    function letterheadSource(
        letterhead: { asset?: number; page?: number } | null | undefined,
    ): LetterheadInput | null | undefined {
        if (letterhead === null || letterhead === undefined) return letterhead
        const { asset, ...rest } = letterhead
        return { ...rest, src: withSource(asset, assets) }
    }
    // The parsed JSON is ours to change.
    const cells = channelCells(wire.channel, assets)
    delete wire.channel
    function regionSource(
        node: WireNode | null | undefined,
    ): NodeInput | null | undefined {
        return node === null || node === undefined
            ? node
            : withSources([node], assets, cells)?.[0]
    }
    for (const page of wire.pages) {
        if (typeof page.background === 'number') {
            page.background = withSource(page.background, assets)
        }
        page.children = withSources(page.children, assets, cells)
        page.letterhead = letterheadSource(page.letterhead) ?? undefined
        page.header = regionSource(page.header) ?? undefined
        page.footer = regionSource(page.footer) ?? undefined
        for (const key of ['first', 'odd', 'even', 'last'] as const) {
            const variant = page[key]
            if (variant === undefined) continue
            page[key] = {
                ...variant,
                header: regionSource(variant.header),
                footer: regionSource(variant.footer),
                letterhead: letterheadSource(variant.letterhead),
            }
        }
    }
    return wire
}

/** Latin-1 text of a PDF, for searching its uncompressed parts. */
export function pdfText(pdf: Uint8Array): string {
    return new TextDecoder('latin1').decode(pdf)
}

/** Number of page objects of a PDF written by the PDF writer (not `/Pages` or `/PageLabel`). */
export function pageCount(pdf: Uint8Array): number {
    return pdfText(pdf).match(/\/Type\/Page(?![A-Za-z])/g)?.length ?? 0
}
