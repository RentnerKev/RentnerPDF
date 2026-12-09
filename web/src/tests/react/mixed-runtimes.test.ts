// Components of one runtime used with the other name the wrong import
// instead of failing with an unrelated React or context error.
import { describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import * as Own from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'
import * as React from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'

describe('mixed runtimes', () => {
    test('a React TocEntry in the own JSX runtime names the import', () => {
        expect(() =>
            Own.renderToIrSync(
                jsx(Own.Document, {
                    children: jsx(Own.Page, {
                        children: jsx(React.TocEntry as never, {
                            target: 'terms',
                            label: 'Terms',
                        }),
                    }),
                }),
            ),
        ).toThrow(
            '<TocEntry> from @rentnerkev/pdf/react renders only with renderToPdf(); with the own JSX runtime, import the components from @rentnerkev/pdf',
        )
    })

    test('an own invoice component in React names the import', async () => {
        for (const [name, component, props] of [
            ['InvoiceParty', Own.InvoiceParty, { party: 'buyer' }],
            ['InvoiceAmount', Own.InvoiceAmount, {}],
            ['InvoiceDate', Own.InvoiceDate, {}],
        ] as const) {
            // oxlint-disable-next-line no-await-in-loop -- one render per component
            await expect(
                renderToMarkup(
                    react(
                        React.Document,
                        {},
                        react(React.Page, {}, react(component as never, props)),
                    ),
                ),
            ).rejects.toThrow(
                `<${name}> from @rentnerkev/pdf renders only as an element of the own JSX runtime`,
            )
        }
    })

    test('an own invoice component called outside a render names the cause', () => {
        expect(() => Own.InvoiceNotes({})).toThrow(
            '<InvoiceNotes> from @rentnerkev/pdf renders only as an element of the own JSX runtime (in JSX or with jsx(), not by calling it); with renderToPdf(), import the components from @rentnerkev/pdf/react',
        )
    })
})
