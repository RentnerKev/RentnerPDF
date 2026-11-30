export type Align = 'left' | 'right'

export interface InvoiceColumn {
    readonly header: string
    readonly align: Align
    /** Relative width; adapters map it to their own column model. */
    readonly weight: number
}

/** The exact strings every adapter prints, so outputs stay comparable. */
export interface InvoiceView {
    readonly title: string
    readonly senderLine: string
    readonly supplierLines: readonly string[]
    readonly recipientLines: readonly string[]
    readonly meta: readonly (readonly [label: string, value: string])[]
    readonly columns: readonly InvoiceColumn[]
    readonly rows: readonly (readonly string[])[]
    readonly totals: readonly (readonly [label: string, value: string])[]
    readonly footerLine: string
}
