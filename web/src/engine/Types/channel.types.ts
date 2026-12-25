import type { Document, TableColumn } from '../../ir/ir.generated.ts'
import type { TableColumnInput } from '../../ir/Types/input.types.ts'

export type ChannelRange = NonNullable<TableColumn['text']>

export type DataChannel = NonNullable<Document['channel']>

/** A data table column to encode; its custom cells as the IR has them. */
export type DataColumn = Omit<TableColumnInput, 'cells'> &
    Pick<TableColumn, 'cells'>

/** Where a data table's column cells go: the channel, or a cache in front of it. */
export interface ChannelCells {
    text(rows: readonly object[], key: string, path: string): ChannelRange
    values(rows: readonly object[], key: string, path: string): ChannelRange
}
