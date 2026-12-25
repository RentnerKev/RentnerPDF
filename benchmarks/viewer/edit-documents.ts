// The documents of the edit-to-visible measurement. The page renders them in
// its worker, the measuring process in its preview route.
import {
    cell,
    document,
    page,
    pageNumber,
    row,
    table,
    text,
    totalPages,
    view,
    type DocumentInput,
} from '../../dist/index.js'

export const editDocuments = ['invoice', 'report'] as const
export type EditDocument = (typeof editDocuments)[number]

/** The marks whose colors tell one edit from the next in a screenshot. */
export const markColors = ['#ff00bf', '#00ff40'] as const

const footer = text({ className: 'text-right text-[8pt]' }, [
    'Page ',
    pageNumber(),
    ' of ',
    totalPages(),
])

const paragraph =
    'The committee reviewed the figures of the quarter, compared them with the plan and agreed on the measures for the next one. '

/** The edited line and its mark, at the top of the first page. */
function edited(count: number) {
    return view({ className: 'mb-4 flex flex-row gap-4' }, [
        view({
            className: 'h-[12mm] w-[12mm]',
            style: { backgroundColor: markColors[count % 2]! },
        }),
        text({ id: 'customer' }, `Example Customer ${count} Ltd`),
    ])
}

/** Two pages with a table, like most invoices and offers. */
function invoice() {
    return [
        table(
            {
                columns: [
                    { width: '1fr' },
                    { width: '25mm' },
                    { width: '30mm' },
                ],
            },
            Array.from({ length: 60 }, (_, index) =>
                row({}, [
                    cell({}, `Service ${index + 1} for the project`),
                    cell({ className: 'text-right' }, `${index + 1}`),
                    cell({ className: 'text-right' }, `${index * 12},50`),
                ]),
            ),
        ),
    ]
}

/** 100 pages of running text. */
function report() {
    return Array.from({ length: 700 }, (_, index) =>
        text({ className: 'mb-2' }, `${index + 1}. ${paragraph.repeat(5)}`),
    )
}

export function editDocument(name: EditDocument, count: number): DocumentInput {
    return document({ title: name, lang: 'en' }, [
        page({ size: 'A4', className: 'p-[20mm] text-sm', footer }, [
            edited(count),
            ...(name === 'report' ? report() : invoice()),
        ]),
    ])
}
