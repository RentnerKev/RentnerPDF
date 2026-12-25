import type { InvoicePresentation } from '../invoice/Types/presentation.types.ts'
import { createContext } from '../jsx/context.ts'

export const InvoiceContext = /*#__PURE__*/ createContext<
    InvoicePresentation | undefined
>(undefined)
