// Compile-time checks for the generated IR types (tsconfig.type-tests.json).
import type {
    DocumentInput,
    EngineOptions,
    ImageNodeInput,
    ir,
    NodeInput,
    RenderResult,
    RenderWarning,
    ViewNodeInput,
} from '../../index.ts'

type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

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
                {
                    t: 'image',
                    asset: 0,
                    alt: 'Logo',
                    role: 'artifact',
                    className: 'w-32 object-contain',
                    style: { objectFit: 'cover', objectPosition: 'top left' },
                },
            ],
        },
        { size: { width: 300, height: 200 } },
    ],
} satisfies ir.Document

// The TypeScript API's documents carry image bytes instead of indices.
export const withImage = {
    pages: [
        {
            children: [
                { t: 'image', src: new Uint8Array(), alt: 'Logo' },
                {
                    t: 'view',
                    children: [{ t: 'image', src: new ArrayBuffer(0) }],
                },
            ],
        },
    ],
} satisfies DocumentInput

export const imageWithoutBytes = {
    // @ts-expect-error -- image nodes need their bytes in `src`.
    pages: [{ children: [{ t: 'image', asset: 0 }] }],
} satisfies DocumentInput

export const imageFromPath = {
    // @ts-expect-error -- paths and URLs are not image sources.
    pages: [{ children: [{ t: 'image', src: 'logo.png' }] }],
} satisfies DocumentInput

export const invalidObjectFit = {
    pages: [
        {
            children: [
                {
                    t: 'image',
                    src: new Uint8Array(),
                    // @ts-expect-error -- object-fit keywords only.
                    style: { objectFit: 'stretch' },
                },
            ],
        },
    ],
} satisfies DocumentInput

// Image inputs follow the generated IR: same fields, `src` for `asset`.
export const imageFieldsMatch: Equal<
    keyof Omit<ImageNodeInput, 'src'>,
    keyof Omit<ir.ImageNode, 'asset'>
> = true

// Text nodes are the same in both; views differ only in their children.
export const textNodesMatch: { t: 'text' } & ir.TextNode extends NodeInput
    ? true
    : false = true
export const viewFieldsMatch: Equal<
    keyof Omit<ViewNodeInput, 'children'>,
    keyof Omit<ir.ViewNode, 'children'>
> = true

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

export const wasmOptions = {
    backend: 'wasm',
    wasmModule: new Uint8Array(),
} satisfies EngineOptions

export const unknownBackend = {
    // @ts-expect-error -- backends are auto, native and wasm.
    backend: 'gpu',
} satisfies EngineOptions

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
