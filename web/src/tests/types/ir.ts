// Compile-time checks for the generated IR types (tsconfig.type-tests.json).
import type {
    CellNodeInput,
    DocumentInput,
    EngineOptions,
    ImageNodeInput,
    ir,
    NodeInput,
    RenderResult,
    RenderWarning,
    WrapDiagnostic,
    RowNodeInput,
    TableNodeInput,
    ViewNodeInput,
} from '../../index.ts'

type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

// @ts-expect-error -- the channel is an internal wire detail.
export type InternalDataChannel = ir.DataChannel
// @ts-expect-error -- column ranges are internal wire details.
export type InternalChannelRange = ir.ChannelRange

export const minimal = { pages: [] } satisfies DocumentInput

export const full = {
    v: 1,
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

export const imageFromDataUrl = {
    pages: [{ children: [{ t: 'image', src: 'data:image/png;base64,' }] }],
} satisfies DocumentInput

export const imageFromUrl = {
    // @ts-expect-error -- image sources are bytes or data URLs, not `URL`s.
    pages: [{ children: [{ t: 'image', src: new URL('data:') }] }],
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
    // @ts-expect-error -- `list` is not an IR v1 node kind.
    pages: [{ children: [{ t: 'list' }] }],
} satisfies DocumentInput

export const invoiceTable = {
    pages: [
        {
            children: [
                {
                    t: 'table',
                    columns: [
                        { width: '1fr' },
                        {
                            width: 80,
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
                    cellClassName: 'px-2 py-1',
                    repeatHeader: true,
                    runningTotals: {
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                    },
                    children: [
                        {
                            t: 'row',
                            header: true,
                            children: [
                                {
                                    t: 'cell',
                                    colSpan: 2,
                                    children: [{ t: 'text', text: 'Items' }],
                                },
                            ],
                        },
                        {
                            t: 'row',
                            className: 'odd:bg-gray-50',
                            children: [
                                {
                                    t: 'cell',
                                    rowSpan: 1,
                                    children: [
                                        { t: 'image', src: new Uint8Array() },
                                    ],
                                },
                                {
                                    t: 'cell',
                                    value: 1250,
                                    style: { verticalAlign: 'bottom' },
                                },
                            ],
                        },
                    ],
                },
            ],
        },
    ],
} satisfies DocumentInput

export const rowOutsideTable = {
    // @ts-expect-error -- rows belong to tables.
    pages: [{ children: [{ t: 'row' }] }],
} satisfies DocumentInput

export const textInRow = {
    pages: [
        {
            children: [
                {
                    t: 'table',
                    children: [
                        {
                            t: 'row',
                            // @ts-expect-error -- rows hold cells only.
                            children: [{ t: 'text', text: 'x' }],
                        },
                    ],
                },
            ],
        },
    ],
} satisfies DocumentInput

export const totalsNeedLabels = {
    pages: [
        {
            children: [
                {
                    t: 'table',
                    // @ts-expect-error -- running totals need both labels.
                    runningTotals: { carryForwardLabel: 'Übertrag' },
                },
            ],
        },
    ],
} satisfies DocumentInput

// Table inputs follow the generated IR; only children differ, and data
// tables carry their rows as `data` instead of the channel's `rows`.
export const tableFieldsMatch: Equal<
    keyof Omit<TableNodeInput, 'children' | 'data'>,
    keyof Omit<ir.TableNode, 'children' | 'rows'>
> = true
export const rowFieldsMatch: Equal<
    keyof Omit<RowNodeInput, 'children'>,
    keyof Omit<ir.RowNode, 'children'>
> = true
export const cellFieldsMatch: Equal<
    keyof Omit<CellNodeInput, 'children'>,
    keyof Omit<ir.CellNode, 'children'>
> = true

export const textWithoutContent = {
    // @ts-expect-error -- text nodes need `text`.
    pages: [{ children: [{ t: 'text' }] }],
} satisfies DocumentInput

export const unknownSize = {
    // @ts-expect-error -- page sizes are named sizes or explicit dimensions.
    pages: [{ size: 'A9' }],
} satisfies DocumentInput

export const labelSizes = {
    pages: [
        { size: 'A6' },
        { size: { width: '100mm', height: '62mm' } },
        { size: { width: 288, height: '6in' } },
    ],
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
    className: 'pading-4',
    suggestion: 'p-4',
} satisfies RenderWarning

export const unknownWarningCode = {
    // @ts-expect-error -- warning codes are a closed set.
    code: 'UNKNOWN',
    message: 'unknown',
} satisfies RenderWarning

export const diagnostic = {
    pageIndex: 0,
    path: 'pages[0].children[1]',
    reason: 'KEEP_WITH_NEXT',
    message: 'moved to the next page to stay with the content after it',
} satisfies WrapDiagnostic

export const unknownWrapReason = {
    pageIndex: 0,
    path: 'pages[0]',
    // @ts-expect-error -- wrap reasons are a closed set.
    reason: 'MOVED',
    message: 'moved',
} satisfies WrapDiagnostic

export const result = {
    pdf: new Uint8Array(),
    pageCount: 1,
    warnings: [warning],
    diagnostics: [diagnostic],
    imageDiagnostics: [],
} satisfies RenderResult

// Phase 7 names: `className` and `pageIndex` replace `class` and `page`.
export const oldWarningField = {
    code: 'UNKNOWN_CLASS',
    message: 'unknown class',
    // @ts-expect-error -- renamed to `className`.
    class: 'pading-4',
} satisfies RenderWarning

// Lists in the input types are readonly, so lists built elsewhere pass.
const sharedChildren: readonly NodeInput[] = [{ t: 'text', text: 'Shared' }]
const sharedPages: readonly DocumentInput['pages'][number][] = [
    { children: sharedChildren },
]
export const readonlyLists = {
    pages: sharedPages,
    meta: { keywords: ['a', 'b'] as const },
} satisfies DocumentInput
export const readonlyNode = {
    t: 'view',
    children: sharedChildren,
} satisfies ViewNodeInput & { t: 'view' }

// `bookmark: false` keeps a node out of the outline; there is no `true`.
export const bookmarkOff = {
    text: 'Draft',
    role: 'h2',
    bookmark: false,
} satisfies ir.TextNode
export const bookmarkTrue = {
    text: 'Draft',
    // @ts-expect-error -- only `false` or a bookmark.
    bookmark: true,
} satisfies ir.TextNode

// Keywords are spelled like CSS; data tables have `totals`, not `footer`.
export const cssKeywords = [
    { t: 'pageNumber', format: 'lower-roman' },
    { t: 'totalPages', format: 'upper-alpha' },
    { t: 'marker', name: 'chapter', select: 'first-except' },
] satisfies ir.Placeholder[]
export const camelCaseKeyword = {
    t: 'pageNumber',
    // @ts-expect-error -- `lower-roman`, like CSS.
    format: 'lowerRoman',
} satisfies ir.Placeholder
export const dataTableTotals = {
    t: 'table',
    data: [],
    columns: [{ key: 'cents', sum: true }],
    totals: { label: 'Total', className: 'font-bold' },
} satisfies TableNodeInput & { t: 'table' }
export const dataTableFooter = {
    t: 'table',
    data: [],
    // @ts-expect-error -- renamed to `totals`.
    footer: { label: 'Total' },
} satisfies TableNodeInput & { t: 'table' }
