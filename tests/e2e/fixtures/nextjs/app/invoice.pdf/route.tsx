/** @jsxImportSource @rentnerkev/pdf */
import { pdfResponse } from '@rentnerkev/pdf'
import type { NextRequest } from 'next/server'
import { pdfEngine, pdfHeaders, requestedBackend } from '../../pdf/engine.ts'
import { Invoice } from '../../pdf/invoice.tsx'

export async function GET(request: NextRequest): Promise<Response> {
    const engine = await pdfEngine(
        requestedBackend(request.nextUrl.searchParams.get('backend')),
    )
    const result = await engine.renderDetailed(<Invoice number="RE-1001" />, {
        signal: AbortSignal.timeout(10_000),
    })
    return pdfResponse(result.pdf, {
        filename: 'RE-1001.pdf',
        headers: pdfHeaders(engine, result),
    })
}
