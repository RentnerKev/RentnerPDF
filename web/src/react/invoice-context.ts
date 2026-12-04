import { createContext } from 'react'
import type { InvoicePresentation } from '../invoice/Types/presentation.ts'

export const InvoiceContext = /*#__PURE__*/ createContext<
    InvoicePresentation | undefined
>(undefined)
