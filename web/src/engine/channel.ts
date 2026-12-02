// The columnar channel (D-06): the cells of data-driven tables travel as
// three buffers next to the IR JSON instead of inside it. Text cells are
// joined and written with one `encodeInto`, with their UTF-16 end offsets
// in a `Uint32Array`; number cells (integer minor units) go into a
// `Float64Array`, NaN for empty cells. Columns reference their cells as
// `{ at, len }`. Rust validates everything again; the checks here give
// errors with the row and key instead of a channel offset.
import type { Document, TableColumn } from '../ir/ir.generated.ts'
import type { TableColumnInput } from '../ir/Types/input.ts'

export type ChannelRange = NonNullable<TableColumn['text']>
export type DataChannel = NonNullable<Document['channel']>

const utf8 = new TextEncoder()

/** Typed arrays use the platform's byte order; the engine reads little-endian. */
const littleEndian = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1

const invalid = (message: string, path: string): Error =>
    // The engine's error format, so the JSX source is added.
    new Error(`INVALID_DOCUMENT: ${message} (at ${path})`)

const describe = (value: unknown): string =>
    value instanceof Date
        ? 'a Date'
        : Array.isArray(value)
          ? 'an array'
          : typeof value === 'object'
            ? 'an object'
            : typeof value === 'function'
              ? 'a function'
              : `a ${typeof value}`

/** The bytes of a typed array, little-endian on every platform. */
const bytesOf = (
    array: Uint32Array | Float64Array,
    write: (view: DataView, offset: number, value: number) => void,
): Uint8Array => {
    if (littleEndian) {
        return new Uint8Array(array.buffer, array.byteOffset, array.byteLength)
    }
    const bytes = new Uint8Array(array.byteLength)
    const view = new DataView(bytes.buffer)
    for (const [index, value] of array.entries()) {
        write(view, index * array.BYTES_PER_ELEMENT, value)
    }
    return bytes
}

/** Where a data table's column cells go: the channel, or a cache in front of it. */
export interface ChannelCells {
    text(rows: readonly object[], key: string, path: string): ChannelRange
    values(rows: readonly object[], key: string, path: string): ChannelRange
}

/** Whether a data table column holds numbers in minor units (`format` or `sum: true`). */
export const isNumberColumn = (column: TableColumnInput): boolean =>
    column.format !== undefined || column.sum === true

/**
 * Writes a data table's cells to the channel, column by column: the row
 * count and the columns with their cell ranges, as the IR has them. `path`
 * is the table's IR path for error messages.
 */
export function encodeDataTable(
    data: unknown,
    columns: readonly TableColumnInput[],
    cells: ChannelCells,
    path: string,
): { rows: number; columns: TableColumn[] } {
    if (!Array.isArray(data)) {
        throw invalid(
            'table data must be an array of row objects',
            `${path}.data`,
        )
    }
    const rows = data as readonly object[]
    const encoded = columns.map((column, index): TableColumn => {
        const { key } = column
        if (typeof key !== 'string') {
            throw invalid(
                'a column of a data table needs the `key` of the row property it shows',
                `${path}.columns[${index}].key`,
            )
        }
        return isNumberColumn(column)
            ? { ...column, values: cells.values(rows, key, path) }
            : { ...column, text: cells.text(rows, key, path) }
    })
    return { rows: rows.length, columns: encoded }
}

/** Collects the cells of a document's data tables. */
export class ColumnarChannel implements ChannelCells {
    readonly #texts: string[] = []
    readonly #ends: number[] = []
    #end = 0
    readonly #values: number[] = []

    /** Whether any column added cells (or an empty column was added). */
    #used = false

    /**
     * Adds the `key` cells of `rows` as text: strings (malformed UTF-16
     * repaired), numbers and bigints with `String()`, `null` and
     * `undefined` as empty cells.
     */
    text(rows: readonly object[], key: string, path: string): ChannelRange {
        this.#used = true
        const at = this.#ends.length
        for (let index = 0; index < rows.length; index++) {
            const value = (rows[index] as Record<string, unknown>)[key]
            let text: string
            if (typeof value === 'string') {
                // A lone surrogate would merge with its neighbour cell's when
                // the cells are joined; U+FFFD keeps the cell's length.
                text = value.isWellFormed() ? value : value.toWellFormed()
            } else if (typeof value === 'number' || typeof value === 'bigint') {
                text = String(value)
            } else if (value === null || value === undefined) {
                text = ''
            } else {
                throw invalid(
                    `column "${key}" shows strings and numbers; row ${index} has ${describe(value)}, format it as a string first`,
                    `${path}.data[${index}].${key}`,
                )
            }
            this.#texts.push(text)
            this.#end += text.length
            this.#ends.push(this.#end)
        }
        return { at, len: rows.length }
    }

    /**
     * Adds the `key` cells of `rows` as numbers: safe integers in minor
     * units (cents), `null` and `undefined` as empty cells.
     */
    values(rows: readonly object[], key: string, path: string): ChannelRange {
        this.#used = true
        const at = this.#values.length
        for (let index = 0; index < rows.length; index++) {
            const value = (rows[index] as Record<string, unknown>)[key]
            if (value === null || value === undefined) {
                this.#values.push(Number.NaN)
                continue
            }
            const number = typeof value === 'bigint' ? Number(value) : value
            if (
                typeof number !== 'number' ||
                !Number.isSafeInteger(number) ||
                (typeof value === 'bigint' && BigInt(number) !== value)
            ) {
                throw invalid(
                    `column "${key}" holds integers in minor units (cents) within ±Number.MAX_SAFE_INTEGER; row ${index} has ${typeof value === 'number' || typeof value === 'bigint' ? String(value) : describe(value)}`,
                    `${path}.data[${index}].${key}`,
                )
            }
            this.#values.push(number)
        }
        return { at, len: rows.length }
    }

    /**
     * Encodes the buffers and adds them with `add`, which returns their
     * asset index; `undefined` if no data table added a column.
     */
    finish(add: (buffer: Uint8Array) => number): DataChannel | undefined {
        if (!this.#used) return undefined
        const joined = this.#texts.join('')
        // One byte per code unit is exact for ASCII; grow once otherwise.
        let text = new Uint8Array(joined.length)
        const first = utf8.encodeInto(joined, text)
        let { written } = first
        if (first.read < joined.length) {
            const grown = new Uint8Array(
                written + (joined.length - first.read) * 3,
            )
            grown.set(text.subarray(0, written))
            written += utf8.encodeInto(
                joined.slice(first.read),
                grown.subarray(written),
            ).written
            text = grown
        }
        const ends = bytesOf(
            Uint32Array.from(this.#ends),
            (view, offset, value) => view.setUint32(offset, value, true),
        )
        const values = bytesOf(
            Float64Array.from(this.#values),
            (view, offset, value) => view.setFloat64(offset, value, true),
        )
        return {
            text: add(text.subarray(0, written)),
            ends: add(ends),
            values: add(values),
        }
    }
}
