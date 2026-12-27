import { document, page, text } from '@rentnerkev/pdf'

export interface Draft {
    readonly number: string
    readonly customer: string
}

/** What a route checks first: the draft comes from the browser. */
export function isDraft(input: unknown): input is Draft {
    return (
        typeof input === 'object' &&
        input !== null &&
        'number' in input &&
        typeof input.number === 'string' &&
        'customer' in input &&
        typeof input.customer === 'string'
    )
}

export function invoiceDocument(draft: Draft) {
    return document({ title: `Invoice ${draft.number}`, lang: 'en' }, [
        page({ size: 'A4', className: 'p-page text-sm' }, [
            text(
                { role: 'h1', className: 'text-2xl font-bold' },
                `Invoice ${draft.number}`,
            ),
            text({ id: 'customer' }, `Customer: ${draft.customer}`),
        ]),
    ])
}
