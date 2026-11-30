import type {
    Align,
    IrDocument,
    IrNode,
    TableColumnIr,
    TableNode,
} from '../ir/Types/ir.types.ts'
import type { ColumnarPayload } from './Types/encoder.types.ts'

/** Slice of the channel a column reads: `count` values from index `at`. */
interface ColumnRef {
    at: number
    len: number
}

/** Column as written into the JSON when its values travel in the channel. */
interface ColumnRefIr {
    h: string
    w: number | undefined
    a: Align | undefined
    s: ColumnRef | undefined
    i: ColumnRef | undefined
}

const textEncoder = new TextEncoder()
let textBuffer = new Uint8Array(1 << 16)

function collectTables(nodes: readonly IrNode[], tables: TableNode[]): void {
    for (const node of nodes) {
        if (node.t === 'table') tables.push(node)
        else if (node.t !== 'text') collectTables(node.c, tables)
    }
}

/**
 * Candidate b: table columns move into a columnar channel; the remaining
 * structure is plain `JSON.stringify` output. Text cells are joined and
 * encoded once (`encodeInto` into a reusable buffer) with UTF-16 end
 * offsets; integer cells go into one `Float64Array`.
 */
export function encodeColumnar(document: IrDocument): ColumnarPayload {
    const tables: TableNode[] = []
    collectTables(document.pages, tables)
    const textColumns: string[][] = []
    const intColumns: number[][] = []
    const originals: TableColumnIr[][] = []
    let stringCount = 0
    let numberCount = 0
    for (const table of tables) {
        originals.push(table.cols)
        const refs: ColumnRefIr[] = table.cols.map((column) => {
            let s: ColumnRef | undefined
            let i: ColumnRef | undefined
            if (column.s) {
                s = { at: stringCount, len: column.s.length }
                stringCount += column.s.length
                textColumns.push(column.s)
            } else if (column.i) {
                i = { at: numberCount, len: column.i.length }
                numberCount += column.i.length
                intColumns.push(column.i)
            }
            return { h: column.h, w: column.w, a: column.a, s, i }
        })
        // JSON.stringify sees references instead of values; restored below.
        ;(table as unknown as { cols: ColumnRefIr[] }).cols = refs
    }
    let json: string
    try {
        json = JSON.stringify(document)
    } finally {
        tables.forEach((table, index) => {
            table.cols = originals[index]!
        })
    }

    const parts: string[] = []
    const ends = new Uint32Array(stringCount)
    let end = 0
    let index = 0
    for (const column of textColumns) {
        parts.push(column.join(''))
        for (const value of column) {
            end += value.length
            ends[index++] = end
        }
    }
    const joined = parts.join('')
    if (textBuffer.length < joined.length * 3) {
        textBuffer = new Uint8Array(
            Math.max(joined.length * 3, textBuffer.length * 2),
        )
    }
    const { written } = textEncoder.encodeInto(joined, textBuffer)

    const numbers = new Float64Array(numberCount)
    let offset = 0
    for (const column of intColumns) {
        numbers.set(column, offset)
        offset += column.length
    }
    return { json, text: textBuffer.subarray(0, written), ends, numbers }
}
