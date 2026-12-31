import type { XmlInvoiceThreadValidator } from '../../invoice/Types/xml-invoice-reader.types.ts'
import type { EngineLifecycle } from '../lifecycle.ts'
import type { Backend, BackendDebugPath } from './backend.types.ts'
import type { WarningReporter } from './warning-reporter.types.ts'

/**
 * What renders the markup of React: the backend of an engine, or the worker
 * that has it.
 */
export interface MarkupBackend extends Pick<
    Backend,
    | 'renderMarkup'
    | 'renderMarkupDetailed'
    | 'renderMarkupPreview'
    | 'encryptPdf'
> {
    /** Like `Backend.markupDebugPaths`; a worker answers later. */
    markupDebugPaths(
        markup: Uint8Array,
        signal?: AbortSignal,
    ): readonly BackendDebugPath[] | Promise<readonly BackendDebugPath[]>
}

/** What the React path renders with: the engine's backend and lifecycle. */
export interface EngineInternals<
    EngineBackend extends MarkupBackend = MarkupBackend,
> {
    readonly backend: EngineBackend
    readonly lifecycle: EngineLifecycle
    /** Validates the XML of invoices on the engine's threads, if it has any. */
    readonly validate: XmlInvoiceThreadValidator | undefined
    /** Passes on the warnings of a render (`onWarning`). */
    readonly report: WarningReporter
    /** `EngineOptions.debugLayout`. */
    readonly debugLayout: boolean | undefined
}
