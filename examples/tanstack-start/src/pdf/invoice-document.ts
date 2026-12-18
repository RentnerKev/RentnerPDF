import {
    cell,
    document,
    page,
    pageNumber,
    row,
    table,
    text,
    totalPages,
} from '@rentnerkev/pdf'
import type { InvoiceDraft } from './invoice-draft.ts'

const euro = { minorUnits: 2, decimal: '.', group: ',', prefix: '€' }

/**
 * The document of the preview and of the PDF. Its ids are the names of the
 * form fields, so a click on the page finds the field behind it.
 */
export function invoiceDocument({ number, customer, items }: InvoiceDraft) {
    const amounts = items.map((item) => item.quantity * item.unitCents)
    const total = amounts.reduce((sum, amount) => sum + amount, 0)

    return document({ title: `Invoice ${number}`, lang: 'en' }, [
        page(
            {
                size: 'A4',
                className: 'p-[20mm] text-sm',
                footer: text({ className: 'text-right text-[8pt]' }, [
                    'Page ',
                    pageNumber(),
                    ' of ',
                    totalPages(),
                ]),
            },
            [
                text(
                    {
                        id: 'number',
                        role: 'h1',
                        className: 'mb-2 text-2xl font-bold',
                    },
                    `Invoice ${number}`,
                ),
                text({ id: 'customer', className: 'mb-8' }, customer),
                table(
                    {
                        columns: [
                            { width: '1fr' },
                            { width: '20mm', align: 'right' },
                            { width: '35mm', align: 'right', format: euro },
                        ],
                        cellClassName: 'px-2 py-1',
                    },
                    [
                        row({ header: true, className: 'border-b font-bold' }, [
                            cell({}, 'Description'),
                            cell({}, 'Quantity'),
                            cell({}, 'Amount'),
                        ]),
                        ...items.map((item, index) =>
                            row({ className: 'odd:bg-gray-50' }, [
                                cell({}, [
                                    text(
                                        { id: `description-${index}` },
                                        item.description,
                                    ),
                                ]),
                                cell({}, String(item.quantity)),
                                cell({ value: amounts[index] }),
                            ]),
                        ),
                        row({ footer: true, className: 'border-t font-bold' }, [
                            cell({ colSpan: 2 }, 'Total'),
                            cell({ value: total }),
                        ]),
                    ],
                ),
            ],
        ),
    ])
}
