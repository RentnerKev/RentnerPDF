// Snippets of docs/usage.md: factories and the IR.
// #region factories
import {
    document,
    page,
    pageNumber,
    render,
    table,
    text,
    totalPages,
    view,
} from '@rentnerkev/pdf'

const report = document({ title: 'Report', lang: 'en' }, [
    page(
        {
            size: 'A4',
            className: 'p-page',
            footer: text({ className: 'text-xs text-right' }, [
                'Page ',
                pageNumber(),
                ' of ',
                totalPages(),
            ]),
        },
        [
            text({ role: 'h1', className: 'text-2xl font-bold' }, 'Report'),
            view({ className: 'mt-4 flex gap-4' }, [
                text({ className: 'flex-1' }, 'Left column'),
                text({ className: 'flex-1' }, 'Right column'),
            ]),
            table({
                data: [{ month: 'January', cents: 125_000 }],
                columns: [
                    { key: 'month', header: 'Month', width: '1fr' },
                    {
                        key: 'cents',
                        header: 'Revenue',
                        format: { minorUnits: 2 },
                    },
                ],
            }),
        ],
    ),
])

const pdf = await render(report)
// #endregion factories

// #region ir
/** @jsxImportSource @rentnerkev/pdf */
import { Document, Page, renderToIr, Text } from '@rentnerkev/pdf'

const ir = await renderToIr(
    <Document title="Snapshot">
        <Page>
            <Text>Hello</Text>
        </Page>
    </Document>,
)
// ir.pages[0].children[0] is { t: 'text', text: 'Hello' }
// #endregion ir

export { ir, pdf }
