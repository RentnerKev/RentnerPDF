import type { Style } from './style.ts'
import type { CellValue, TableColumn } from './table.ts'

/** Prototype IR as produced in JavaScript by paths A and B (input to Rust). */
export interface IrDocument {
    v: 1
    meta: IrMeta
    pages: IrPage[]
    data: IrDataSet[]
    assets: IrAsset[]
}

export interface IrMeta {
    title?: string
    lang?: string
    author?: string
}

export interface IrPage {
    size?: string
    orientation?: string
    cls?: string
    style?: Style
    id?: string
    header?: IrChild[]
    footer?: IrChild[]
    c: IrChild[]
}

export type IrNodeKind =
    | 'view'
    | 'text'
    | 'span'
    | 'image'
    | 'table'
    | 'row'
    | 'cell'
    | 'pageNumber'
    | 'totalPages'

export interface IrNode {
    t: IrNodeKind
    cls?: string
    style?: Style
    role?: string
    id?: string
    asset?: number
    alt?: string
    columns?: readonly TableColumn<object>[]
    data?: number
    repeatHeader?: boolean
    header?: boolean
    colSpan?: number
    c?: IrChild[]
}

export type IrChild = string | IrNode

export interface IrDataSet {
    rows: CellValue[][]
}

export interface IrAsset {
    kind: 'image'
}
