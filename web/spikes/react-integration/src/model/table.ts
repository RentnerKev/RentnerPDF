/** Number format applied in Rust to integer minor units (no floats for money). */
export interface NumberFormat {
    readonly minorUnits?: number
    readonly decimal?: string
    readonly group?: string
    readonly prefix?: string
    readonly suffix?: string
}

/** A serializable column definition for data-driven and element tables. */
export interface TableColumn<TRow extends object = Record<string, unknown>> {
    readonly key: Extract<keyof TRow, string>
    readonly header: string
    readonly width?: string
    readonly align?: 'left' | 'center' | 'right'
    readonly format?: NumberFormat
    readonly sum?: boolean
}

/** One encoded data cell as it travels to Rust. */
export type CellValue = string | number | null
