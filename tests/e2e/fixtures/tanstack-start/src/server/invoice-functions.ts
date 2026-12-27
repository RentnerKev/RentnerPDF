import { createServerFn } from '@tanstack/react-start'
import { getRequest } from '@tanstack/react-start/server'
import { invoicePdfResponse } from './invoice-pdf.ts'

/** The same PDF through a server function, called from the page. */
export const getInvoicePdf = createServerFn({ method: 'GET' })
    .validator((number: string) => number)
    .handler(({ data }) => invoicePdfResponse(getRequest(), data))
