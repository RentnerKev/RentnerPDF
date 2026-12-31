// The schema of the draft. The guide shows it with Zod; the snippet tests have
// no such library, so this one follows Standard Schema by hand.
import type { StandardSchema } from '@rentnerkev/pdf'
import type { Draft } from './invoice.tsx'

function isDraft(input: unknown): input is Draft {
    return (
        typeof input === 'object' &&
        input !== null &&
        'number' in input &&
        typeof input.number === 'string' &&
        'customer' in input &&
        typeof input.customer === 'string'
    )
}

export const invoiceDraft: StandardSchema<Draft> = {
    '~standard': {
        version: 1,
        validate: (input) =>
            isDraft(input)
                ? { value: input }
                : { issues: [{ message: 'The draft is incomplete' }] },
    },
}
