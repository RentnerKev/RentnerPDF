import type { SourceLocation } from '../../jsx/Types/element.types.ts'
import type { RentnerPdfWarningCode } from './render-result.types.ts'

/**
 * Stable error codes for rendering, page export and e-invoicing.
 * `ENGINE_CLOSED` is a call to an engine after its `close()`.
 * `UNSUPPORTED_LETTERHEAD` comes from the WebAssembly engine only: a
 * letterhead in a document with a `standard`, which only the native engine
 * draws. `INVALID_PAGE_SELECTION` and `UNSUPPORTED_PDF` come from
 * `exportPages` and `mergePdfs`; the latter also from `getInvoiceFile`, with
 * `encrypted` in `details.reason` for an encrypted PDF. `INVOICE_INVALID` is an invoice that breaks
 * a business rule (`details.rule`; `details.validation` is `basic` for the
 * rules of the input and `full` for those of the written XML, with its
 * findings as JSON in `details.findings`), or invoice XML that
 * `renderXmlInvoice()` cannot read (`details.status`). For wrong values and
 * basic rules, `path` and `details.rule` are those of the first mistake, and
 * `details.issues` lists all as the JSON of an `InvoiceIssue[]`.
 */
export type RentnerPdfErrorCode =
    | 'INVALID_DOCUMENT'
    | 'FONT_NOT_FOUND'
    | 'UNSUPPORTED_FONT'
    | 'UNSUPPORTED_IMAGE'
    | 'UNSUPPORTED_CLASS'
    | 'LIMIT_EXCEEDED'
    | 'INCOMPLETE_RENDER'
    | 'ABORTED'
    | 'STANDARD_VIOLATION'
    | 'UNSUPPORTED_LETTERHEAD'
    | 'INVALID_PAGE_SELECTION'
    | 'UNSUPPORTED_PDF'
    | 'INVOICE_INVALID'
    | 'INTERNAL'
    | 'ENGINE_CLOSED'

export interface RentnerPdfErrorOptions extends ErrorOptions {
    /** JSX source of the element the error is about (development runtime). */
    source?: SourceLocation
    /** `strict` mode: the code of the warning the error was made from. */
    warning?: RentnerPdfWarningCode
    /** Code-specific facts, such as the rule of an invalid e-invoice. */
    details?: Readonly<Record<string, string>>
    /** Text of the message after the path, such as further mistakes. */
    more?: string
}

/**
 * An engine error as the bindings, the TypeScript backends and the render
 * worker transport it: the `rentnerpdf` property of the thrown `Error`,
 * which `toRentnerPdfError` turns into a `RentnerPdfError`.
 */
export interface EngineErrorData {
    readonly code: RentnerPdfErrorCode
    /** The message without code and path. */
    readonly message: string
    /** IR path of the offending node or field, such as `pages[0].children[2].className`. */
    readonly path?: string
    /**
     * Code-specific facts as strings: the `warning` a strict mode error was
     * made from. A code that needs more, such as the EN 16931 rule of an
     * invalid e-invoice, adds its fields here; the transport stays the same.
     */
    readonly details?: Readonly<Record<string, string>>
}

/** Maps an IR path of the rendered document to the JSX source that built it. */
export type SourceLocator = (path: string) => SourceLocation | undefined
