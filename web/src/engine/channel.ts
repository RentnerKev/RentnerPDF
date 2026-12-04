// The columnar channel (D-06): the cells of data-driven tables travel as
// three buffers next to the IR JSON instead of inside it. Text cells are
// joined and UTF-8 encoded, with their UTF-16 end offsets
// in a `Uint32Array`; number cells (integer minor units) go into a
// `Float64Array`, NaN for empty cells. Columns reference their cells as
// `{ at, len }`. Rust validates everything again; the checks here give
// errors with the row and key instead of a channel offset.
import type { Document, TableColumn } from '../ir/ir.generated.ts'
import type { TableColumnInput } from '../ir/Types/input.ts'

export type ChannelRange = NonNullable<TableColumn['text']>
export type DataChannel = NonNullable<Document['channel']>

/** A data table column to encode; its custom cells as the IR has them. */
export type DataColumn = Omit<TableColumnInput, 'cells'> &
    Pick<TableColumn, 'cells'>

let utf8: TextEncoder | undefined

/** Typed arrays use the platform's byte order; the engine reads little-endian. */
let littleEndian: boolean | undefined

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

type NumericCells = Uint32Array<ArrayBuffer> | Float64Array<ArrayBuffer>

/** Reserve a complete column while keeping growth amortized across tables. */
function reserve<T extends NumericCells>(
    array: T,
    length: number,
    allocate: (length: number) => T,
): T {
    if (array.length >= length) return array
    const next = allocate(Math.max(length, array.length * 2))
    next.set(array)
    return next
}

const endOffsets = (length: number): Uint32Array<ArrayBuffer> =>
    new Uint32Array(length)
const minorUnits = (length: number): Float64Array<ArrayBuffer> =>
    new Float64Array(length)

/** The exact bytes of a typed array, little-endian on every platform. */
const bytesOf = (
    array: NumericCells,
    length: number,
    write: (view: DataView, offset: number, value: number) => void,
): Uint8Array<ArrayBuffer> => {
    if (
        (littleEndian ??= new Uint8Array(new Uint32Array([1]).buffer)[0] === 1)
    ) {
        const exact = array.length === length ? array : array.slice(0, length)
        return new Uint8Array(exact.buffer)
    }
    const bytes = new Uint8Array(length * array.BYTES_PER_ELEMENT)
    const view = new DataView(bytes.buffer)
    for (const [index, value] of array.subarray(0, length).entries()) {
        write(view, index * array.BYTES_PER_ELEMENT, value)
    }
    return bytes
}

function encodeText(text: string): Uint8Array<ArrayBuffer> {
    const encoder = (utf8 ??= new TextEncoder())
    if (/\P{ASCII}/u.test(text)) return encoder.encode(text)
    // An ASCII code unit takes exactly one byte. Encode directly into the
    // buffer the worker will transfer.
    const bytes = new Uint8Array(text.length)
    encoder.encodeInto(text, bytes)
    return bytes
}

/** Where a data table's column cells go: the channel, or a cache in front of it. */
export interface ChannelCells {
    text(rows: readonly object[], key: string, path: string): ChannelRange
    values(rows: readonly object[], key: string, path: string): ChannelRange
}

/** Whether a data table column holds numbers in minor units (`format` or `sum: true`). */
const isNumberColumn = (column: DataColumn): boolean =>
    column.format !== undefined || column.sum === true

/**
 * Writes a data table's cells to the channel, column by column: the row
 * count and the columns with their cell ranges, as the IR has them. `path`
 * is the table's IR path for error messages.
 */
export function encodeDataTable(
    data: unknown,
    columns: readonly DataColumn[],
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
    #ends = endOffsets(0)
    #values = minorUnits(0)
    #textCells = 0
    #numberCells = 0

    /** Whether any column added cells (or an empty column was added). */
    #used = false

    /**
     * Adds the `key` cells as text. Numbers and bigints use `String()`.
     * Null and undefined produce empty cells.
     */
    text(rows: readonly object[], key: string, path: string): ChannelRange {
        this.#used = true
        const at = this.#textCells
        const length = rows.length
        const ends = (this.#ends = reserve(this.#ends, at + length, endOffsets))
        const texts = this.#texts
        let end = ends[at - 1] ?? 0
        for (let index = 0; index < length; index++) {
            const value = (rows[index] as Record<string, unknown>)[key]
            let text: string
            if (typeof value === 'string') {
                // Repair a trailing high surrogate before joining cells so it
                // cannot pair with the next cell's low surrogate. UTF-8 encoding
                // repairs the remaining lone surrogates.
                const last = value.charCodeAt(value.length - 1)
                text =
                    last >= 0xd800 && last <= 0xdbff
                        ? value.toWellFormed()
                        : value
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
            texts[at + index] = text
            end += text.length
            ends[at + index] = end
        }
        this.#textCells += length
        texts.length = this.#textCells
        return { at, len: length }
    }

    /**
     * Adds the `key` cells of `rows` as numbers: safe integers in minor
     * units (cents), `null` and `undefined` as empty cells.
     */
    values(rows: readonly object[], key: string, path: string): ChannelRange {
        this.#used = true
        const at = this.#numberCells
        const length = rows.length
        const values = (this.#values = reserve(
            this.#values,
            at + length,
            minorUnits,
        ))
        for (let index = 0; index < length; index++) {
            const value = (rows[index] as Record<string, unknown>)[key]
            if (value === null || value === undefined) {
                values[at + index] = Number.NaN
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
            values[at + index] = number
        }
        this.#numberCells += length
        return { at, len: length }
    }

    /**
     * Encodes the buffers and adds them with `add`, which returns their
     * asset index; `undefined` if no data table added a column.
     */
    finish(
        add: (buffer: Uint8Array<ArrayBuffer>) => number,
    ): DataChannel | undefined {
        if (!this.#used) return undefined
        const texts = this.#texts
        const text = encodeText(
            (texts.length === this.#textCells
                ? texts
                : texts.slice(0, this.#textCells)
            ).join(''),
        )
        const ends = bytesOf(
            this.#ends,
            this.#textCells,
            (view, offset, value) => view.setUint32(offset, value, true),
        )
        const values = bytesOf(
            this.#values,
            this.#numberCells,
            (view, offset, value) => view.setFloat64(offset, value, true),
        )
        return {
            text: add(text),
            ends: add(ends),
            values: add(values),
        }
    }
}
