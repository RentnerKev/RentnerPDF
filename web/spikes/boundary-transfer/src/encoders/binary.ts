import type {
    Align,
    IrDocument,
    IrNode,
    Role,
    Style,
    TableNode,
} from '../ir/Types/ir.types.ts'

/**
 * Candidate c: compact binary IR. The layout is documented in
 * `core/spikes/boundary-transfer/crates/transfer-ir/src/binary.rs`.
 *
 * Strings go into a string table that is joined and written with a single
 * `TextEncoder.encodeInto` call, followed by the UTF-16 length of each
 * string; Rust converts those to byte offsets. Repeated strings (class
 * names, colors, headers) are interned; text content and table cells are
 * appended without a lookup, which measured faster than interning them.
 */

const HEADER_LEN = 16
const MAGIC = [0x52, 0x50, 0x49, 0x52] // "RPIR"
const VERSION = 1

const kinds = { page: 0, view: 1, text: 2, table: 3 } as const
const roles: Record<Role, number> = {
    h1: 0,
    h2: 1,
    h3: 2,
    p: 3,
    figure: 4,
    artifact: 5,
}
const aligns: Record<Align, number> = { start: 0, center: 1, end: 2 }

const textEncoder = new TextEncoder()
let buffer = new ArrayBuffer(1 << 16)
let bytes = new Uint8Array(buffer)
let view = new DataView(buffer)
let pos = 0
let strings: string[] = []
let stringIds = new Map<string, number>()

function ensure(extra: number): void {
    if (pos + extra <= bytes.length) return
    const next = new ArrayBuffer(Math.max(pos + extra, buffer.byteLength * 2))
    new Uint8Array(next).set(bytes.subarray(0, pos))
    buffer = next
    bytes = new Uint8Array(next)
    view = new DataView(next)
}

function varint(value: number): void {
    while (value > 0x7f) {
        bytes[pos++] = (value & 0x7f) | 0x80
        value >>>= 7
    }
    bytes[pos++] = value
}

function f32(value: number): void {
    view.setFloat32(pos, value, true)
    pos += 4
}

function intern(value: string): number {
    let id = stringIds.get(value)
    if (id === undefined) {
        id = strings.length
        strings.push(value)
        stringIds.set(value, id)
    }
    return id
}

function append(value: string): number {
    strings.push(value)
    return strings.length - 1
}

function writeStyle(style: Style): void {
    const mask =
        (style.w !== undefined ? 1 : 0) |
        (style.h !== undefined ? 2 : 0) |
        (style.p !== undefined ? 4 : 0) |
        (style.m !== undefined ? 8 : 0) |
        (style.fs !== undefined ? 16 : 0) |
        (style.fw !== undefined ? 32 : 0) |
        (style.color !== undefined ? 64 : 0) |
        (style.bg !== undefined ? 128 : 0)
    bytes[pos++] = mask
    if (style.w !== undefined) f32(style.w)
    if (style.h !== undefined) f32(style.h)
    if (style.p !== undefined) f32(style.p)
    if (style.m !== undefined) f32(style.m)
    if (style.fs !== undefined) f32(style.fs)
    if (style.fw !== undefined) varint(style.fw)
    if (style.color !== undefined) varint(intern(style.color))
    if (style.bg !== undefined) varint(intern(style.bg))
}

function writeTable(table: TableNode): void {
    const first = table.cols[0]
    const rows = first?.s?.length ?? first?.i?.length ?? 0
    ensure(10)
    varint(table.cols.length)
    varint(rows)
    for (const column of table.cols) {
        ensure(16)
        varint(intern(column.h))
        bytes[pos++] =
            (column.w !== undefined ? 1 : 0) |
            (column.a !== undefined ? 2 : 0) |
            (column.i !== undefined ? 4 : 0)
        if (column.w !== undefined) f32(column.w)
        if (column.a !== undefined) bytes[pos++] = aligns[column.a]
        if (column.i) {
            if (column.i.length !== rows) throw new Error('Ragged table')
            const padding = (8 - (pos & 7)) & 7
            ensure(padding + rows * 8)
            bytes.fill(0, pos, pos + padding)
            pos += padding
            new Float64Array(buffer, pos, rows).set(column.i)
            pos += rows * 8
        } else if (column.s) {
            if (column.s.length !== rows) throw new Error('Ragged table')
            ensure(rows * 5)
            for (const value of column.s) varint(append(value))
        } else {
            throw new Error('Column without values')
        }
    }
}

function writeNode(node: IrNode): void {
    ensure(64)
    const role = node.t === 'table' ? undefined : node.role
    bytes[pos++] = kinds[node.t]
    bytes[pos++] =
        (node.cls !== undefined ? 1 : 0) |
        (node.style !== undefined ? 2 : 0) |
        (role !== undefined ? 4 : 0)
    if (node.cls !== undefined) varint(intern(node.cls))
    if (node.style !== undefined) writeStyle(node.style)
    if (role !== undefined) bytes[pos++] = roles[role]
    switch (node.t) {
        case 'page':
        case 'view':
            varint(node.c.length)
            for (const child of node.c) writeNode(child)
            break
        case 'text':
            varint(append(node.x))
            break
        case 'table':
            writeTable(node)
            break
    }
}

/**
 * Encodes into a reusable buffer. The result is a view that the next call
 * overwrites; hand it to Rust (or copy it) before encoding again.
 */
export function encodeBinary(document: IrDocument): Uint8Array {
    pos = HEADER_LEN
    strings = []
    stringIds = new Map()
    ensure(16)
    const title = document.meta.title
    varint(title === undefined ? 0 : intern(title) + 1)
    varint(document.pages.length)
    for (const page of document.pages) writeNode(page)

    const stringsStart = pos
    const joined = strings.join('')
    ensure(joined.length * 3 + (strings.length + 1) * 5)
    pos += textEncoder.encodeInto(joined, bytes.subarray(pos)).written
    const lengthsStart = pos
    varint(strings.length)
    for (const value of strings) varint(value.length)

    bytes.set(MAGIC, 0)
    bytes[4] = VERSION
    bytes.fill(0, 5, 8)
    view.setUint32(8, stringsStart, true)
    view.setUint32(12, lengthsStart, true)
    return bytes.subarray(0, pos)
}
