// Compile-time checks for the generated IR types (tsconfig.type-tests.json).
import type { DocumentInput, ir } from '../../index.ts'

export const minimal = { pages: [] } satisfies DocumentInput

export const full = {
    v: 0,
    meta: { title: 'Invoice', keywords: ['a'], lang: 'de-DE' },
    pages: [
        {
            size: 'A4',
            orientation: 'landscape',
            children: [
                {
                    t: 'view',
                    role: 'section',
                    children: [{ t: 'text', text: 'Hi', alt: 'Greeting' }],
                },
            ],
        },
        { size: { width: 300, height: 200 } },
    ],
} satisfies ir.Document

export const unknownNode = {
    // @ts-expect-error -- `table` is not an IR v0 node kind.
    pages: [{ children: [{ t: 'table' }] }],
} satisfies DocumentInput

export const textWithoutContent = {
    // @ts-expect-error -- text nodes need `text`.
    pages: [{ children: [{ t: 'text' }] }],
} satisfies DocumentInput

export const unknownSize = {
    // @ts-expect-error -- page sizes are named sizes or explicit dimensions.
    pages: [{ size: 'B5' }],
} satisfies DocumentInput
