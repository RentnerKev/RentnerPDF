import type { SourceLocation } from '../../jsx/Types/element.ts'
import type { RentnerPdfWarningCode } from './render-result.ts'

/**
 * Stable error codes shared with the Rust engine (`rentnerpdf::ErrorCode`).
 * `ENGINE_CLOSED` is a call to an engine after its `close()`.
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
    | 'INTERNAL'
    | 'ENGINE_CLOSED'

export interface RentnerPdfErrorOptions extends ErrorOptions {
    /** JSX source of the element the error is about (development runtime). */
    source?: SourceLocation
    /** `strict` mode: the code of the warning the error was made from. */
    warning?: RentnerPdfWarningCode
}

/** Maps an IR path of the rendered document to the JSX source that built it. */
export type SourceLocator = (path: string) => SourceLocation | undefined
