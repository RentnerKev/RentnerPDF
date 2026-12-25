import type { InvoiceXmlCheck } from '../invoice/Types/generated-xml.types.ts'
import { createContext } from '../jsx/context.ts'

/**
 * How the evaluation of a document with `eInvoice` checks its XML with the
 * full rules: `evaluateSync()` provides a synchronous check, and engines
 * that validate on threads of their own provide their validation.
 */
export const InvoiceCheckContext = /*#__PURE__*/ createContext<InvoiceXmlCheck>(
    { sync: false },
)
