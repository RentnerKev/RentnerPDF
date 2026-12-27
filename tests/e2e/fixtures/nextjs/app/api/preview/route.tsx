/** @jsxImportSource @rentnerkev/pdf */
import { previewResponse } from '@rentnerkev/pdf'
import { Invoice } from '../../../pdf/invoice.tsx'

/** What the preview checks post: `waitMs` stands for slow data. */
interface Draft {
    readonly number: string
    readonly waitMs: number
}

function isDraft(input: unknown): input is Draft {
    return (
        typeof input === 'object' &&
        input !== null &&
        'number' in input &&
        typeof input.number === 'string' &&
        'waitMs' in input &&
        typeof input.waitMs === 'number'
    )
}

/**
 * The status of every answer, or its error, and `open` until there is one: the
 * consumer check reads them.
 */
const answers: (number | string)[] = []

export const dynamic = 'force-dynamic'

export function GET(): Response {
    return Response.json(answers)
}

/** Lays out the pages of the invoice for a live preview. */
export async function POST(request: Request): Promise<Response> {
    const index = answers.push('open') - 1
    try {
        const response = await previewResponse(request, async (input) => {
            if (!isDraft(input))
                return new Response('Invalid invoice', { status: 422 })
            await new Promise((resolve) => setTimeout(resolve, input.waitMs))
            if (input.number === 'RE-0') throw new Error('No such invoice')
            return <Invoice number={input.number} />
        })
        answers[index] = response.status
        return response
    } catch (error) {
        answers[index] = String(error)
        throw error
    }
}
