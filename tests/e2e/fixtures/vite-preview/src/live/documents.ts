// The documents of the live preview checks. They use the factories, so the
// Playwright process renders the same documents for its server route.
import {
    cell,
    document,
    image,
    link,
    page,
    pageNumber,
    row,
    svg,
    table,
    text,
    totalPages,
    view,
    type DocumentInput,
} from '@rentnerkev/pdf'

export interface LiveDraft {
    readonly customer: string
    readonly note: string
    /** Rows of the item table; enough rows make several pages. */
    readonly items: number
}

/** An editable invoice whose parts name the fields they come from. */
export function liveInvoice({
    customer,
    note,
    items,
}: LiveDraft): DocumentInput {
    return document({ title: 'Invoice', lang: 'en' }, [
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
                    { role: 'h1', className: 'mb-4 text-2xl font-bold' },
                    'Invoice',
                ),
                text({ id: 'customer', className: 'mb-2' }, customer),
                text(
                    {
                        id: 'note',
                        dataset: { field: 'note' },
                        className: 'mb-4',
                    },
                    note,
                ),
                link({ href: 'https://example.com/terms' }, [text('Terms')]),
                table(
                    { columns: [{ width: '1fr' }, { width: '30mm' }] },
                    Array.from({ length: items }, (_, index) =>
                        row({ dataset: { line: index + 1 } }, [
                            cell({}, `Service ${index + 1}`),
                            cell(
                                { className: 'text-right' },
                                `${index + 1},00`,
                            ),
                        ]),
                    ),
                ),
            ],
        ),
    ])
}

const chart = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
<defs><linearGradient id="a"><stop stop-color="#0ea5e9"/><stop offset="1" stop-color="#7c3aed"/></linearGradient>
<clipPath id="c"><circle cx="150" cy="50" r="40"/></clipPath></defs>
<rect width="90" height="90" x="5" y="5" rx="12" fill="url(#a)"/>
<g clip-path="url(#c)" opacity=".7"><rect x="100" width="100" height="50" fill="#f97316"/><rect x="100" y="50" width="100" height="50" fill="#16a34a"/></g>
<path d="M10 80 Q60 10 110 60 T190 30" fill="none" stroke="#111827" stroke-width="4" stroke-dasharray="10 4" stroke-linecap="round"/>
<text x="20" y="50" font-size="16" fill="white">Chart</text></svg>`

const paragraph =
    'The preview shows ligatures such as office and fluffy, kerning such as AVATAR, accents such as déjà vu and Größe, and it breaks lines like the PDF. '

function decorated() {
    return [
        text(
            { className: 'text-3xl font-bold text-blue-800' },
            'Shapes and text',
        ),
        text({ className: 'mt-2 text-sm text-justify' }, paragraph.repeat(4)),
        view({ className: 'mt-4 flex flex-row gap-4' }, [
            view({
                className:
                    'h-[25mm] w-[40mm] rounded-xl border-2 border-dashed border-red-600 bg-yellow-200',
            }),
            view({
                className:
                    'h-[25mm] w-[40mm] rounded-full border-8 border-sky-600 bg-emerald-300',
            }),
            view({
                className:
                    'h-[25mm] w-[40mm] border-y-4 border-double border-purple-700 bg-purple-300 opacity-60',
            }),
        ]),
        text(
            { className: 'mt-4 text-lg italic underline decoration-red-500' },
            [
                'Plain, ',
                {
                    t: 'span',
                    className: 'font-bold text-emerald-700',
                    text: 'bold',
                },
                ' and ',
                { t: 'span', className: 'line-through', text: 'removed' },
            ],
        ),
        view(
            {
                className:
                    'mt-4 h-[12mm] w-[60mm] overflow-hidden rounded-lg bg-gray-200',
            },
            [text({ className: 'text-4xl' }, 'Clipped by its box')],
        ),
    ]
}

/** Boxes, text and images that fade as a whole, some inside of others. */
function faded(photo: Uint8Array) {
    return [
        view({ className: 'bg-amber-200 p-4 opacity-50' }, [
            view({ className: 'h-[20mm] w-[60mm] rounded-xl bg-blue-700' }),
            view(
                {
                    className:
                        'mt-[-10mm] ml-[20mm] w-[60mm] bg-rose-500 p-2 opacity-60',
                },
                [text({ className: 'text-xl text-white' }, 'Inside')],
            ),
        ]),
        text({ className: 'mt-4 text-lg' }, [
            'Dark and ',
            {
                t: 'span',
                className: 'bg-yellow-300 underline opacity-40',
                text: 'faded',
            },
            ' text',
        ]),
        image({
            src: photo,
            alt: 'Photo',
            className:
                'mt-4 h-[40mm] w-[60mm] rounded-lg object-cover opacity-30',
        }),
        text({ className: 'opacity-0' }, 'Invisible'),
    ]
}

/** Gradients behind boxes and text, one of them inside of a faded box. */
function gradients() {
    return [
        ...[
            'bg-linear-to-br from-sky-400 via-white to-indigo-700',
            'rounded-full bg-radial-[at_25%_30%] from-yellow-200 to-red-700',
            'border-8 border-black/30 bg-conic-45/longer from-red-600 to-red-600',
            'bg-lime-200 bg-conic from-blue-700 to-transparent',
            'bg-linear-[90deg,#f00_25%,#0a0_25%,#0a0_75%,#00f_75%] opacity-50',
        ].map((className) =>
            view({ className: `mb-4 h-[25mm] w-[90mm] ${className}` }),
        ),
        text({ className: 'text-2xl' }, [
            'Plain and ',
            {
                t: 'span',
                className: 'bg-linear-to-r from-amber-200 to-rose-400',
                text: 'marked words that go on in the next line of the paragraph',
            },
        ]),
    ]
}

/** Turned, mirrored and slanted boxes, one inside of another. */
function transformed(photo: Uint8Array) {
    return [
        ...[
            'rotate-12 border-4 border-sky-700 bg-sky-200',
            '-rotate-6 rounded-xl bg-linear-to-r from-lime-300 to-teal-700',
            '-scale-x-100 skew-x-12 border-4 border-dashed border-red-700',
            'scale-75 -rotate-90 overflow-hidden bg-amber-300 opacity-60',
        ].map((className) =>
            view(
                { className: `mb-8 ml-8 h-[24mm] w-[70mm] p-2 ${className}` },
                [
                    text({ className: 'text-xl font-bold' }, 'Turned box'),
                    text(
                        { className: 'origin-left scale-125 rotate-12 italic' },
                        'A line that turns once more',
                    ),
                ],
            ),
        ),
        image({
            src: photo,
            alt: 'Photo',
            className:
                'ml-8 h-[30mm] w-[45mm] -rotate-12 rounded-lg object-cover',
        }),
    ]
}

/** Shadows and rings around and inside of square, round and turned boxes. */
function shadows(photo: Uint8Array) {
    return [
        ...[
            'bg-white shadow-sm ring-1 ring-black/10',
            'rounded-xl bg-white shadow-xl shadow-sky-700',
            'rounded-lg shadow-[4px_6px_12px_3px_rgb(0_0_0/0.6)]',
            'rounded-full border-2 border-teal-700 shadow-[0_0_60px_#0f766e]',
            'rounded-lg bg-sky-100 inset-shadow-[2px_4px_10px_#075985]',
            'bg-amber-100 shadow-[6px_6px_#b45309] inset-ring-4 inset-ring-red-600',
            'rotate-6 rounded-lg bg-white opacity-70 shadow-[0_8px_16px_black]',
            'scale-x-125 -skew-x-12 rounded-lg shadow-[0_0_20px_black]',
        ].map((className) =>
            view(
                { className: `mb-7 ml-10 h-[18mm] w-[70mm] p-2 ${className}` },
                [text('Box with a shadow')],
            ),
        ),
        image({
            src: photo,
            alt: 'Photo',
            className: 'ml-8 h-[20mm] w-[30mm] rounded-lg shadow-lg ring-2',
        }),
    ]
}

/** Columns with a box, a picture and a link that are split over them. */
function columns(photo: Uint8Array) {
    const words = 'Every parcel now passes three stations instead of seven. '
    return [
        view({ className: 'columns-3 gap-6' }, [
            text({ className: 'text-justify' }, words.repeat(5)),
            view(
                {
                    className:
                        'my-3 rounded-lg border-2 border-teal-700 bg-linear-to-b from-teal-50 to-teal-300 p-3 shadow-md',
                },
                [text(words.repeat(6))],
            ),
            image({ src: photo, alt: 'Photo', className: 'mb-3 w-full' }),
            text({ className: 'opacity-60' }, words.repeat(5)),
            text({ className: 'break-before-column underline' }, words),
        ]),
        view({ className: 'grid grid-cols-2 gap-4 mt-6' }, [
            text({ className: 'columns-2 bg-sky-100 p-2' }, words.repeat(3)),
            text(
                { className: 'columns-2 bg-amber-100 p-2', dir: 'rtl' },
                words.repeat(3),
            ),
        ]),
    ]
}

/** Space and lines between the children of boxes and the cells of tables. */
function spaced() {
    const words = ['One', 'Two', 'Three', 'Four']
    const boxes = words.map((word) =>
        text({ className: 'bg-sky-100 px-2' }, word),
    )
    return [
        ...[
            'space-y-2 divide-y-2 divide-teal-600',
            'flex space-x-4 divide-x divide-dashed divide-rose-600',
            'flex flex-row-reverse space-x-4 space-x-reverse divide-x-4 divide-x-reverse divide-double',
            'grid grid-cols-2 divide-y divide-gray-400/50',
        ].map((className) => view({ className: `mb-6 ${className}` }, boxes)),
        view(
            { className: 'mb-6 flex space-x-4 divide-x-2', dir: 'rtl' },
            boxes,
        ),
        table(
            {
                className: 'divide-y divide-gray-400',
                columns: [{ width: '1fr' }, { width: '30mm' }],
            },
            words.map((word) =>
                row({ className: 'divide-x divide-dotted' }, [
                    cell({ className: 'p-2' }, word),
                    cell({ className: 'p-2' }, 'Cell'),
                ]),
            ),
        ),
        table(
            {
                className: 'mt-6 border-collapse border-4 border-gray-700',
                cellClassName: 'border border-gray-400 p-2',
                columns: [{ width: '1fr' }, { width: '30mm' }],
            },
            ['', 'border-y-4 border-double', 'border-dashed'].map((className) =>
                row({ className }, [
                    cell({ className: 'border-e-4 border-teal-600' }, 'Wide'),
                    cell({ className }, 'Cell'),
                ]),
            ),
        ),
    ]
}

/** Styled lines, aligned items and boxes that are not drawn. */
function aligned(photo: Uint8Array) {
    const lines = [
        'underline decoration-double decoration-teal-600',
        'underline decoration-dotted decoration-2 underline-offset-4',
        'line-through decoration-dashed decoration-rose-600',
        'overline decoration-4 decoration-sky-500/50',
        'underline decoration-wavy decoration-red-600',
    ]
    const words = ['One', 'Two', 'Three', 'Four']
    const boxes = words.map((word) =>
        text({ className: 'bg-sky-100 px-2' }, word),
    )
    return [
        ...lines.map((className) =>
            text({ className: `mb-2 text-xl ${className}` }, [
                'A line with ',
                { t: 'span', className: 'text-3xl font-bold', text: 'larger' },
                ' words',
            ]),
        ),
        ...[
            'justify-items-center',
            'place-items-end',
            'place-content-center-safe',
            'justify-items-stretch',
        ].map((className) =>
            view(
                {
                    className: `mt-4 grid h-[20mm] grid-cols-[30mm_50mm] border ${className}`,
                },
                boxes,
            ),
        ),
        ...['flex gap-4', 'grid grid-cols-4'].map((className) =>
            view({ className: `mt-4 items-baseline border ${className}` }, [
                text({ className: 'text-3xl font-bold' }, '480'),
                text({ className: 'text-xs' }, 'EUR'),
                view({ className: 'border-2 p-2' }, boxes.slice(0, 2)),
                image({ src: photo, alt: 'Photo', className: 'h-[8mm]' }),
            ]),
        ),
        view({ className: 'invisible mt-4 border bg-red-600 p-2 shadow-md' }, [
            text('Not drawn'),
            image({ src: photo, alt: 'Photo', className: 'h-[10mm] w-[15mm]' }),
            text({ className: 'visible bg-amber-200' }, 'Drawn again'),
        ]),
        text({ className: 'mt-4' }, [
            'A gap ',
            {
                t: 'span',
                className: 'invisible underline',
                text: 'of some words',
            },
            ' in a line',
        ]),
    ]
}

/** The documents that the preview and the PDF show side by side. */
export const comparisons: Readonly<
    Record<string, (files: ComparisonFiles) => DocumentInput>
> = {
    shapes: () =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, decorated()),
        ]),
    images: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, [
                svg({ src: chart, alt: 'Chart', className: 'w-[120mm]' }),
                image({
                    src: photo,
                    alt: 'Photo',
                    className: 'mt-4 h-[40mm] w-[60mm] rounded-lg object-cover',
                }),
            ]),
        ]),
    opacity: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, faded(photo)),
        ]),
    gradients: () =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, gradients()),
        ]),
    transforms: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, transformed(photo)),
        ]),
    shadows: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, shadows(photo)),
        ]),
    columns: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, columns(photo)),
        ]),
    spaced: () =>
        document({ lang: 'en' }, [page({ className: 'p-[15mm]' }, spaced())]),
    aligned: ({ photo }) =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, aligned(photo)),
        ]),
    emoji: () =>
        document({ lang: 'en' }, [
            page({ className: 'p-[15mm]' }, [
                text({ className: 'text-4xl' }, '😀 ❤️ 🚀'),
            ]),
        ]),
    letterhead: ({ letterhead: src }) =>
        document({ lang: 'en' }, [
            page({ letterhead: { src }, className: 'p-[40mm]' }, [
                text({ className: 'text-xl' }, 'Text on a letterhead'),
            ]),
        ]),
    fields: () =>
        document(
            {
                lang: 'en',
                formFields: [
                    {
                        type: 'text',
                        name: 'customer',
                        label: 'Customer',
                        value: 'Example Ltd',
                        page: 1,
                        rect: { x: 60, y: 120, width: 200, height: 24 },
                    },
                    {
                        type: 'checkbox',
                        name: 'paid',
                        label: 'Paid',
                        checked: true,
                        page: 1,
                        rect: { x: 60, y: 160, width: 16, height: 16 },
                    },
                ],
            },
            [page({ className: 'p-[20mm]' }, [text('Form')])],
        ),
}

export interface ComparisonFiles {
    readonly photo: Uint8Array
    readonly letterhead: Uint8Array
}

/** A letterhead with a gradient, a transparent shape and text. */
export function letterhead(): DocumentInput {
    return document({ lang: 'en' }, [
        page({ className: 'p-[10mm]' }, [
            svg({ src: chart, alt: 'Logo', className: 'w-[60mm]' }),
            view({
                className:
                    'mt-[-10mm] ml-[20mm] h-[20mm] w-[40mm] bg-rose-500 opacity-50',
            }),
            text({ className: 'mt-2 text-xs text-gray-500' }, 'Example Ltd'),
        ]),
    ])
}
