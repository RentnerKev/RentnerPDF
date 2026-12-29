import type { XmlInvoiceThreadValidator } from '../../invoice/Types/xml-invoice-reader.types.ts'
import type { EngineLifecycle } from '../lifecycle.ts'
import type { Backend } from './backend.types.ts'
import type { WarningReporter } from './warning-reporter.types.ts'

/** What the React path renders with: the engine's backend and lifecycle. */
export interface EngineInternals {
    readonly backend: Backend
    readonly lifecycle: EngineLifecycle
    /** Validates the XML of invoices on the engine's threads, if it has any. */
    readonly validate: XmlInvoiceThreadValidator | undefined
    /** Passes on the warnings of a render (`onWarning`). */
    readonly report: WarningReporter
    /** `EngineOptions.debugLayout`. */
    readonly debugLayout: boolean | undefined
}
