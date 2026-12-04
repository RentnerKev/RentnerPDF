// The column of a data table's custom cell: the data `Table` provides it
// around what a column's `cell` returns, and `Cell` writes it as its
// `column` attribute, which places the cell in the column. `Row` clears it,
// so the cells of rows inside a custom cell stay row cells.
import { createContext } from 'react'

/** The custom cell's column index; `undefined` outside custom cells. */
export const CellColumnContext = /*#__PURE__*/ (() => {
    const context = createContext<number | undefined>(undefined)
    context.displayName = 'RentnerPdfCellColumn'
    return context
})()
