import type { IrAsset, IrDataSet } from '../model/ir.ts'
import type { CellValue, TableColumn } from '../model/table.ts'

/**
 * Per-render registry for binary assets and table data. Every path uses it:
 * the own runtime and the walker put the result into the JSON IR, the React
 * path sends it as the side channel next to the markup. Entries are keyed by
 * object identity, so a component that renders twice (Suspense retry) or a
 * logo used on several pages is registered once.
 */
export interface RenderRegistry {
    /** Asset buffers in index order; they travel next to the IR. */
    readonly assets: Uint8Array[]
    readonly assetTable: IrAsset[]
    readonly data: IrDataSet[]
    asset(bytes: Uint8Array): number
    dataSet<TRow extends object>(
        rows: readonly TRow[],
        columns: readonly TableColumn<TRow>[],
    ): number
    /** Cached JSON for a `columns` array (React path attribute). */
    columnsJson(columns: readonly TableColumn<never>[]): string
    /** `{ data, assets }` as sent next to React markup. */
    sideChannel(): string
}

function cellValue(value: unknown): CellValue {
    if (typeof value === 'number' || typeof value === 'string') return value
    if (value === null || value === undefined) return null
    return String(value)
}

/** Encodes rows row-major in column order (columnar transfer is Spike C). */
export function encodeRows<TRow extends object>(
    rows: readonly TRow[],
    columns: readonly TableColumn<TRow>[],
): CellValue[][] {
    const keys = columns.map((column) => column.key)
    const width = keys.length
    // Preallocated arrays: hot path for 10,000-row tables (the measured form).
    // oxlint-disable-next-line unicorn/no-new-array
    const encoded: CellValue[][] = new Array(rows.length)
    for (let index = 0; index < rows.length; index++) {
        const row = rows[index] as Record<string, unknown>
        // oxlint-disable-next-line unicorn/no-new-array
        const cells: CellValue[] = new Array(width)
        for (let column = 0; column < width; column++) {
            cells[column] = cellValue(row[keys[column] as string])
        }
        encoded[index] = cells
    }
    return encoded
}

export function createRegistry(): RenderRegistry {
    const assets: Uint8Array[] = []
    const assetTable: IrAsset[] = []
    const data: IrDataSet[] = []
    const assetIds = new Map<Uint8Array, number>()
    const dataIds = new Map<object, Map<object, number>>()
    const columnsCache = new WeakMap<object, string>()
    return {
        assets,
        assetTable,
        data,
        asset(bytes) {
            let id = assetIds.get(bytes)
            if (id === undefined) {
                id = assets.length
                assets.push(bytes)
                assetTable.push({ kind: 'image' })
                assetIds.set(bytes, id)
            }
            return id
        },
        dataSet(rows, columns) {
            let byColumns = dataIds.get(rows)
            if (byColumns === undefined) {
                byColumns = new Map()
                dataIds.set(rows, byColumns)
            }
            let id = byColumns.get(columns)
            if (id === undefined) {
                id = data.length
                data.push({ rows: encodeRows(rows, columns) })
                byColumns.set(columns, id)
            }
            return id
        },
        columnsJson(columns) {
            let json = columnsCache.get(columns)
            if (json === undefined) {
                json = JSON.stringify(columns)
                columnsCache.set(columns, json)
            }
            return json
        },
        sideChannel() {
            return JSON.stringify({ data, assets: assetTable })
        },
    }
}
