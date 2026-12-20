import { createContext } from '../jsx/context.ts'

/**
 * Whether the evaluation of a document with `eInvoice` is synchronous, so
 * that the full validation of its XML cannot wait for its module to load:
 * `evaluateSync()` provides `true`.
 */
export const InvoiceSyncContext = /*#__PURE__*/ createContext(false)
