import { renderToPdfDetailed } from '@rentnerkev/pdf/react'
import type { NextApiRequest, NextApiResponse } from 'next'
import { createElement } from 'react'
import { pdfEngine, pdfHeaders, requestedBackend } from '../../pdf/engine.ts'
import { loadInvoice } from '../../pdf/invoice-data.ts'
import { ReportDocument } from '../../pdf/report.tsx'

export default async function handler(
    request: NextApiRequest,
    response: NextApiResponse,
): Promise<void> {
    const engine = await pdfEngine(requestedBackend(request.query.backend))
    const result = await renderToPdfDetailed(
        createElement(ReportDocument, { invoice: loadInvoice('RE-1001') }),
        { engine, timeoutMs: 10_000 },
    )
    for (const [name, value] of Object.entries(pdfHeaders(engine, result)))
        response.setHeader(name, value)
    response.setHeader('content-type', 'application/pdf')
    response.send(Buffer.from(result.pdf))
}
