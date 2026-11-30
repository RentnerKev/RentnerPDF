import type { Align, Role, Style } from './ir.types.ts'

/** Props shared by all nodes, as a JSX runtime would receive them. */
export interface NodeProps {
    className?: string
    style?: Style
    role?: Role
}

/** A `Table` column bound to a key of the row objects. */
export interface TableColumn<Row> {
    key: keyof Row & string
    header: string
    width?: number
    align?: Align
}

/** `<Table data columns>`: rows stay plain objects in user code. */
export interface TableProps<Row> {
    className?: string
    style?: Style
    data: readonly Row[]
    columns: readonly TableColumn<Row>[]
}
