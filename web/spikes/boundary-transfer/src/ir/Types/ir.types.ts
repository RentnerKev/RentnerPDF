/**
 * Prototype IR as JavaScript objects. Short keys mirror the Rust serde
 * names (`core/spikes/boundary-transfer/crates/transfer-ir/src/ir.rs`).
 * Nodes keep a stable shape; absent optional values are `undefined`.
 */

export type Role = 'h1' | 'h2' | 'h3' | 'p' | 'figure' | 'artifact'

export type Align = 'start' | 'center' | 'end'

/** Typed style fields; lengths in points. */
export interface Style {
    w?: number
    h?: number
    p?: number
    m?: number
    fs?: number
    fw?: number
    color?: string
    bg?: string
}

export interface ElementNode {
    t: 'page' | 'view'
    cls: string | undefined
    style: Style | undefined
    role: Role | undefined
    c: IrNode[]
}

export interface TextNode {
    t: 'text'
    cls: string | undefined
    style: Style | undefined
    role: Role | undefined
    x: string
}

/** One table column, column-major: text cells in `s`, integers in `i`. */
export interface TableColumnIr {
    h: string
    w: number | undefined
    a: Align | undefined
    s: string[] | undefined
    i: number[] | undefined
}

export interface TableNode {
    t: 'table'
    cls: string | undefined
    style: Style | undefined
    cols: TableColumnIr[]
}

export type IrNode = ElementNode | TextNode | TableNode

export interface IrDocument {
    v: 1
    meta: { title: string | undefined }
    pages: ElementNode[]
}
