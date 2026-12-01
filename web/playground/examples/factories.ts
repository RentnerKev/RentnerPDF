// The same building blocks without JSX: the factories return the document IR
// that both JSX paths compile to. Useful for generated documents and tests.
import {
    document,
    page,
    pageNumber,
    table,
    text,
    totalPages,
    view,
} from '@rentnerkev/pdf'

const rows = [
    { item: 'Consulting', hours: 6, cents: 72000 },
    { item: 'Implementation', hours: 14, cents: 168000 },
    { item: 'Review', hours: 2, cents: 24000 },
]

export default document({ title: 'Factories', lang: 'en' }, [
    page(
        {
            size: 'A4',
            className: 'p-[20mm] text-[10pt]',
            footer: text({ className: 'text-right text-[8pt] text-gray-500' }, [
                'Page ',
                pageNumber(),
                ' of ',
                totalPages(),
            ]),
        },
        [
            text(
                { role: 'h1', className: 'mb-4 text-[16pt] font-bold' },
                'Built with factories',
            ),
            view({ className: 'mb-4 flex gap-4' }, [
                view({ className: 'flex-1 bg-teal-50 p-3' }, [
                    text({ className: 'font-bold' }, 'document(), page()'),
                    text('Metadata, page size, header and footer.'),
                ]),
                view({ className: 'flex-1 bg-gray-100 p-3' }, [
                    text({ className: 'font-bold' }, 'view(), text()'),
                    text('Boxes with Tailwind classes, wrapped text.'),
                ]),
            ]),
            table({
                data: rows,
                columns: [
                    { key: 'item', header: 'Item', width: '1fr' },
                    {
                        key: 'hours',
                        header: 'Hours',
                        width: '20mm',
                        align: 'right',
                    },
                    {
                        key: 'cents',
                        header: 'Amount',
                        width: '30mm',
                        align: 'right',
                        sum: true,
                        format: {
                            minorUnits: 2,
                            decimal: ',',
                            group: '.',
                            suffix: ' €',
                        },
                    },
                ],
                cellClassName: 'px-1 py-1',
                headerClassName: 'border-b border-gray-900 font-bold',
                footer: { label: 'Total', className: 'border-t font-bold' },
            }),
        ],
    ),
])
