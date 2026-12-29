import { document, page, text, type DocumentInput } from '@rentnerkev/pdf'

/** The outline of an invoice as an IR document, built in the browser. */
export function invoiceOutline(number: string): DocumentInput {
    return document({ title: `Invoice ${number}`, lang: 'en' }, [
        page({ size: 'A4', className: 'p-8' }, [
            text({ role: 'h1', className: 'font-bold' }, `Invoice ${number}`),
        ]),
    ])
}
