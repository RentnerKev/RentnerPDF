// The columnar channel (D-06): the cells of data-driven tables travel as
// three buffers next to the IR JSON instead of inside it. Text cells are
// written as UTF-8 with their UTF-16 end offsets as little-endian u32s;
// number cells (integer minor units) go into little-endian f64s, NaN for
// empty cells. Columns reference their cells as
// `{ at, len }`. Rust validates everything again; the checks here give
// errors with the row and key instead of a channel offset.
import type { Document, TableColumn } from '../ir/ir.generated.ts'
import type { TableColumnInput } from '../ir/Types/input.types.ts'
import { concatBytes, utf8Encoder } from './bytes.ts'
import { engineError } from './errors.ts'

export type ChannelRange = NonNullable<TableColumn['text']>
export type DataChannel = NonNullable<Document['channel']>

/** A data table column to encode; its custom cells as the IR has them. */
export type DataColumn = Omit<TableColumnInput, 'cells'> &
    Pick<TableColumn, 'cells'>

function invalid(message: string, path: string): Error {
    return engineError('INVALID_DOCUMENT', message, path)
}

function describe(value: unknown): string {
    return value instanceof Date
        ? 'a Date'
        : Array.isArray(value)
          ? 'an array'
          : typeof value === 'object'
            ? 'an object'
            : typeof value === 'function'
              ? 'a function'
              : `a ${typeof value}`
}

function rowAt(
    rows: readonly object[],
    index: number,
    path: string,
): Record<string, unknown> {
    const row: unknown = rows[index]
    if (row === null || row === undefined) {
        throw invalid(
            `table data must be an array of row objects; row ${index} is ${String(row)}`,
            `${path}.data[${index}]`,
        )
    }
    return row as Record<string, unknown>
}

type Bytes = Uint8Array<ArrayBuffer>
const MAX_CHANNEL_OFFSET = 0xffffffff
function textLimit(path: string): Error {
    return engineError('LIMIT_EXCEEDED', 'channel text is too long', path)
}

/** Reserve UTF-8 bytes while keeping growth amortized across cells. */
function reserve(bytes: Bytes, length: number): Bytes {
    if (bytes.length >= length) return bytes
    const next = new Uint8Array(
        Math.min(MAX_CHANNEL_OFFSET, Math.max(length, bytes.length * 2)),
    )
    next.set(bytes)
    return next
}

/** Where a data table's column cells go: the channel, or a cache in front of it. */
export interface ChannelCells {
    text(rows: readonly object[], key: string, path: string): ChannelRange
    values(rows: readonly object[], key: string, path: string): ChannelRange
}

/** Whether a data table column holds numbers in minor units (`format` or `sum: true`). */
function isNumberColumn(column: DataColumn): boolean {
    return column.format !== undefined || column.sum === true
}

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
    #bytes = new Uint8Array(0)
    #byteLength = 0
    #utf16Length = 0
    #ends: Bytes[] = []
    #values: Bytes[] = []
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
        const ends = new Uint8Array(length * 4)
        const view = new DataView(ends.buffer)
        let bytes =
            length > 0
                ? reserve(this.#bytes, this.#byteLength + length * 12)
                : this.#bytes
        let byte = this.#byteLength
        let end = this.#utf16Length
        for (let index = 0; index < length; index++) {
            const value = rowAt(rows, index, path)[key]
            const text =
                typeof value === 'string'
                    ? value
                    : typeof value === 'number' || typeof value === 'bigint'
                      ? String(value)
                      : value === null || value === undefined
                        ? ''
                        : undefined
            if (text === undefined) {
                throw invalid(
                    `column "${key}" shows strings and numbers; row ${index} has ${describe(value)}, format it as a string first`,
                    `${path}.data[${index}].${key}`,
                )
            }
            const len = text.length
            end += len
            if (end > MAX_CHANNEL_OFFSET || byte + len > MAX_CHANNEL_OFFSET)
                throw textLimit(path)
            if (bytes.length < byte + len) bytes = reserve(bytes, byte + len)
            for (let unit = 0; unit < len; unit++) {
                const code = text.charCodeAt(unit)
                if (code <= 0x7f) {
                    bytes[byte++] = code
                    continue
                }
                const max = byte + (len - unit) * 3
                if (bytes.length < max) bytes = reserve(bytes, max)
                if (code < 0xd800 || code > 0xdfff) {
                    const need = code <= 0x7ff ? 2 : 3
                    if (byte + need > MAX_CHANNEL_OFFSET) throw textLimit(path)
                    if (need === 2) {
                        bytes[byte++] = 0xc0 | (code >> 6)
                    } else {
                        bytes[byte++] = 0xe0 | (code >> 12)
                        bytes[byte++] = 0x80 | ((code >> 6) & 0x3f)
                    }
                    bytes[byte++] = 0x80 | (code & 0x3f)
                } else {
                    const { read, written } = utf8Encoder().encodeInto(
                        text.slice(unit),
                        new Uint8Array(bytes.buffer, byte),
                    )
                    if (read !== len - unit) throw textLimit(path)
                    byte += written
                    break
                }
            }
            view.setUint32(index * 4, end, true)
        }
        this.#bytes = bytes
        this.#byteLength = byte
        this.#utf16Length = end
        this.#ends.push(ends)
        this.#textCells += length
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
        const values = new Uint8Array(length * 8)
        const view = new DataView(values.buffer)
        for (let index = 0; index < length; index++) {
            const value = rowAt(rows, index, path)[key]
            if (value === null || value === undefined) {
                view.setFloat64(index * 8, Number.NaN, true)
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
            view.setFloat64(index * 8, number, true)
        }
        this.#values.push(values)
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
        const text =
            this.#bytes.length === this.#byteLength
                ? this.#bytes
                : this.#bytes.slice(0, this.#byteLength)
        // Complete columns go into transferable buffers of the exact size.
        const ends = concatBytes(this.#ends, this.#textCells * 4)
        const values = concatBytes(this.#values, this.#numberCells * 8)
        this.#bytes = text
        this.#ends = [ends]
        this.#values = [values]
        return {
            text: add(text),
            ends: add(ends),
            values: add(values),
        }
    }
}
