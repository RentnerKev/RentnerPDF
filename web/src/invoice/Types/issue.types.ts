/**
 * Notes a mistake in the input of an invoice at `path`, such as
 * `lines[0].unitCode`, so that one error can name them all. The rule is
 * `INVOICE_INPUT` unless the mistake breaks one of EN 16931.
 */
export type ReportMistake = (
    path: string,
    message: string,
    rule?: string,
) => void
