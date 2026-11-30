// Compile-time checks for the generated IR types (tsconfig.type-tests.json).
import type {
    DocumentInput,
    EngineOptions,
    ir,
    RenderResult,
    RenderWarning,
} from '../../index.ts'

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

export const styled = {
    pages: [
        {
            className: 'p-page bg-paper text-ink',
            style: { paddingTop: '15mm', lineHeight: 1.4 },
            children: [
                {
                    t: 'view',
                    className: 'flex gap-4',
                    style: {
                        display: 'flex',
                        justifyContent: 'space-between',
                        gap: 12,
                        gridTemplateColumns: '30mm 1fr auto',
                    },
                    children: [
                        {
                            t: 'text',
                            text: 'Total',
                            className: 'text-sm font-bold',
                            style: {
                                color: 'oklch(37% 0.01 260)',
                                fontSize: '10pt',
                                fontWeight: 700,
                                textAlign: 'right',
                                breakInside: 'avoid',
                            },
                        },
                    ],
                },
            ],
        },
    ],
} satisfies DocumentInput

export const unknownStyleProperty = {
    pages: [
        {
            // @ts-expect-error -- typed style properties are camelCase CSS names.
            style: { colour: 'red' },
        },
    ],
} satisfies DocumentInput

export const invalidDisplay = {
    // @ts-expect-error -- `display` takes the values the engine supports.
    pages: [{ style: { display: 'table' } }],
} satisfies DocumentInput

export const fontWeightIsNumeric = {
    // @ts-expect-error -- font weights are numbers such as 400 and 700.
    pages: [{ style: { fontWeight: 'bold' } }],
} satisfies DocumentInput

export const strictOptions = { strict: true } satisfies EngineOptions

export const warning = {
    code: 'UNKNOWN_CLASS',
    message: 'unknown class',
    path: 'pages[0]',
    class: 'pading-4',
    suggestion: 'p-4',
} satisfies RenderWarning

export const unknownWarningCode = {
    // @ts-expect-error -- warning codes are a closed set.
    code: 'UNKNOWN',
    message: 'unknown',
} satisfies RenderWarning

export const result = {
    pdf: new Uint8Array(),
    pageCount: 1,
    warnings: [warning],
} satisfies RenderResult
