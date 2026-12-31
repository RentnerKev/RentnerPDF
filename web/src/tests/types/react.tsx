/** @jsxImportSource react */
// Compile-time checks for @rentnerkev/pdf/react (tsconfig.type-tests.json):
// the React components take exactly the own runtime's props with
// `ReactNode` as node type, so switching paths is an import change.
import {
    createContext,
    type ReactElement,
    type ReactNode,
    type SyntheticEvent,
    use,
    useContext,
} from 'react'
import * as own from '../../index.ts'
import * as react from '../../react.ts'
import { labelSchema } from './standard-schema.ts'

type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

type PropsOf<C> = C extends (props: infer P) => unknown ? P : never

// Props that hold nodes: children, and a page's header, footer and variants.
type NonNode<P> = Omit<
    P,
    'children' | 'header' | 'footer' | 'first' | 'odd' | 'even' | 'last'
>

/** The React component's props equal the shared props with `ReactNode`. */
type ReactProps<C extends keyof typeof react, P> = Equal<
    PropsOf<(typeof react)[C]>,
    P
>

/** The non-node props of both paths are the same. */
type SharedProps<C extends keyof typeof react & keyof typeof own> = Equal<
    NonNode<PropsOf<(typeof react)[C]>>,
    NonNode<PropsOf<(typeof own)[C]>>
>

export const documentProps: ReactProps<
    'Document',
    own.DocumentProps<ReactNode>
> = true
export const pageProps: ReactProps<'Page', own.PageProps<ReactNode>> = true
export const headerProps: ReactProps<
    'Header',
    own.HeaderProps<ReactNode>
> = true
export const footerProps: ReactProps<
    'Footer',
    own.FooterProps<ReactNode>
> = true
export const viewProps: ReactProps<'View', own.ViewProps<ReactNode>> = true
export const textProps: ReactProps<'Text', own.TextProps<ReactNode>> = true
export const imageProps: ReactProps<'Image', own.ImageProps> = true
export const svgProps: ReactProps<'Svg', own.SvgProps> = true
export const linkProps: ReactProps<'Link', own.LinkProps<ReactNode>> = true
export const anchorProps: ReactProps<'Anchor', own.AnchorProps> = true
export const pageBreakProps: ReactProps<'PageBreak', own.PageBreakProps> = true
export const keepProps: ReactProps<'Keep', own.KeepProps<ReactNode>> = true
export const rowProps: ReactProps<'Row', own.RowProps<ReactNode>> = true
export const cellProps: ReactProps<'Cell', own.CellProps<ReactNode>> = true
export const pageNumberProps: ReactProps<'PageNumber', own.PageNumberProps> =
    true
export const totalPagesProps: ReactProps<'TotalPages', own.TotalPagesProps> =
    true
export const markerProps: ReactProps<'Marker', own.MarkerProps> = true
export const noteProps: ReactProps<'Note', own.NoteProps<ReactNode>> = true

export const sharedDocument: SharedProps<'Document'> = true
export const sharedPage: SharedProps<'Page'> = true
export const sharedHeader: SharedProps<'Header'> = true
export const sharedFooter: SharedProps<'Footer'> = true
export const sharedView: SharedProps<'View'> = true
export const sharedText: SharedProps<'Text'> = true
export const sharedImage: SharedProps<'Image'> = true
export const sharedSvg: SharedProps<'Svg'> = true
export const sharedLink: SharedProps<'Link'> = true
export const sharedAnchor: SharedProps<'Anchor'> = true
export const sharedPageBreak: SharedProps<'PageBreak'> = true
export const sharedKeep: SharedProps<'Keep'> = true
export const sharedRow: SharedProps<'Row'> = true
export const sharedCell: SharedProps<'Cell'> = true
export const sharedPageNumber: SharedProps<'PageNumber'> = true
export const sharedTotalPages: SharedProps<'TotalPages'> = true
export const sharedMarker: SharedProps<'Marker'> = true
export const sharedNote: SharedProps<'Note'> = true

interface Item {
    readonly name: string
    readonly amountCents: number | null
}

// Tables are generic over the row type in both paths; the columns'
// `cell` returns the path's nodes.
export const reactTable: Equal<
    Parameters<typeof react.Table<Item>>[0],
    own.TableProps<ReactNode> | own.DataTableProps<Item, ReactNode>
> = true
export const ownTable: Equal<
    Parameters<typeof own.Table<Item>>[0],
    own.TableProps<own.PdfNode> | own.DataTableProps<Item, own.PdfNode>
> = true

export const regionNodes: Equal<
    PropsOf<typeof react.Page>['header'],
    ReactNode | undefined
> = true

// Every component of the own runtime has a React twin of the same name.
type OwnComponentName =
    | 'Anchor'
    | 'Cell'
    | 'Document'
    | 'Footer'
    | 'Header'
    | 'Image'
    | 'Keep'
    | 'Link'
    | 'Marker'
    | 'Note'
    | 'Page'
    | 'PageBreak'
    | 'PageNumber'
    | 'Row'
    | 'Svg'
    | 'Table'
    | 'Text'
    | 'TotalPages'
    | 'View'
export const sameNames: Equal<
    Extract<keyof typeof own, OwnComponentName>,
    Extract<keyof typeof react, OwnComponentName>
> = true

// The 05 – API example: hooks, context, use() and a data table.
const BrandContext = createContext({ accent: 'text-brand' })

function Heading({
    children,
    className,
}: {
    children: ReactNode
    className?: string
}) {
    const brand = useContext(BrandContext)
    return (
        <react.Text
            role="h1"
            className={`text-2xl font-bold ${brand.accent} ${className ?? ''}`}
        >
            {children}
        </react.Text>
    )
}

const invoiceColumns: react.TableColumn<Item>[] = [
    { key: 'name', header: 'Item', width: '1fr' },
    {
        key: 'amountCents',
        header: 'Amount',
        align: 'right',
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
        sum: true,
    },
]

type NamedItem = Item & { readonly name: 'Sample' }
const namedInvoiceColumns: readonly react.TableColumn<NamedItem>[] =
    invoiceColumns

export const dataTableWithReusedColumns = (
    <react.Table data={[] as Item[]} columns={namedInvoiceColumns} />
)

const subtotal: react.RunningTotalsInput = {
    label: 'Subtotal',
    className: 'italic',
}
export const labeledDataTables = [
    <react.Table
        key="words"
        data={[] as Item[]}
        columns={invoiceColumns}
        totals="Total"
        runningTotals="Subtotal"
    />,
    <react.Table
        key="object"
        data={[] as Item[]}
        columns={invoiceColumns}
        runningTotals={subtotal}
    />,
    <react.Table
        key="none"
        data={[] as Item[]}
        columns={invoiceColumns}
        // @ts-expect-error -- the rows need a label.
        runningTotals={{ className: 'italic' }}
    />,
]

export function Invoice({
    invoice,
}: {
    invoice: Promise<{ number: string; overdue: boolean; items: Item[] }>
}): ReactElement {
    const data = use(invoice)
    return (
        <react.Document title={`Invoice ${data.number}`} lang="de-DE">
            <react.Page
                size="A4"
                className="px-[20mm] py-[15mm]"
                footer={
                    <react.Text className="text-xs text-right">
                        Page <react.PageNumber /> of <react.TotalPages />
                    </react.Text>
                }
            >
                <Heading className={data.overdue ? 'text-red-600' : undefined}>
                    Invoice
                </Heading>
                <react.Table
                    data={data.items}
                    columns={invoiceColumns}
                    repeatHeader
                />
            </react.Page>
        </react.Document>
    )
}

export const rendering: Promise<Uint8Array<ArrayBuffer>> = react.renderToPdf(
    <Invoice
        invoice={Promise.resolve({ number: '1', overdue: false, items: [] })}
    />,
    { timeoutMs: 10_000, signal: AbortSignal.timeout(20_000) },
)

export async function answered(
    request: Request,
    engine: own.Engine,
): Promise<Response> {
    react.pdfResponse(await rendering, { download: true }) satisfies Response
    // @ts-expect-error -- a request needs the document to render.
    void react.pdfResponse(request)
    return react.pdfResponse(request, <react.Document />, {
        engine,
        filename: 'invoice.pdf',
        timeoutMs: 10_000,
    })
}

export async function previewed(
    request: Request,
    engine: own.Engine,
): Promise<Response> {
    void react.previewResponse(request, async () => <react.Document />)
    void react.previewResponse(
        request,
        ({ label }) => <react.Document title={label.trim()} />,
        { schema: labelSchema },
    )
    // @ts-expect-error -- the input is unknown until the route checks it.
    void react.previewResponse(request, (input) => <p>{input.number}</p>)
    return react.previewResponse(
        request,
        (input) =>
            typeof input === 'string' ? (
                <react.Document title={input} />
            ) : (
                new Response('Invalid invoice', { status: 400 })
            ),
        { engine, timeoutMs: 10_000 },
    )
}

// Without an engine, the page shares one in the worker of the package.
export function usePreviews(
    input: own.RenderInput | null,
    engine: own.WorkerEngine,
) {
    void react.usePdf(<react.Document />, { engine, debounceMs: 0 })
    void react.usePdf(input).state.url
    void react.usePdf(undefined, { debounceMs: 0 })
    void react.usePdf(input, { engine: undefined })
    void react.usePdf(input, { engine })
    void react.usePdf(input, { engine: Promise.resolve(engine) })
    void react.usePdf(input, { engine: () => own.createWorkerEngine() })
    void react.usePdf(input, { onError: (error: unknown) => error })
    // @ts-expect-error -- the options of an engine belong to the engine.
    void react.usePdf(input, { fonts: [] })
    return [
        <react.PdfPreview document={input} />,
        <react.PdfPreview document={input} engine={engine} title="PDF" />,
        <react.PdfPreview
            document={input}
            fallback={<p>Rendering …</p>}
            error={(error) => <p role="alert">{String(error)}</p>}
            onError={console.error}
        />,
        <react.PdfPreview
            document={input}
            // @ts-expect-error -- it reports renders, not events of the page.
            onError={(event: SyntheticEvent) => event.preventDefault()}
        />,
        // A document of React components, with the options of a live preview.
        <react.PdfPreview
            document={<react.Document />}
            toolbar
            sidebar
            fileName="invoice.pdf"
            onElementClick={({ id, dataset, page }) => [id, dataset, page]}
        />,
        // @ts-expect-error -- pages follow at once, `usePdf()` has a delay.
        <react.PdfPreview document={input} debounceMs={200} />,
        // @ts-expect-error -- the pages are no `<iframe>` of their own.
        <react.PdfPreview document={input} loading="lazy" />,
        // @ts-expect-error -- the page renders `document` itself.
        <react.PdfPreview document={input} render="/api/preview" />,
        // @ts-expect-error -- an engine renders, a worker does not.
        <react.PdfPreview document={input} engine={new Worker('/w.js')} />,
    ]
}

/** The button takes what a `<button>` takes, and what to show meanwhile. */
export function downloads(
    input: own.RenderInput | null,
    engine: own.WorkerEngine,
) {
    return [
        <react.PdfDownload document={input}>Download</react.PdfDownload>,
        <react.PdfDownload document={<react.Document />} />,
        <react.PdfDownload
            document={input}
            fileName="invoice.pdf"
            engine={engine}
            fallback={<em>Rendering …</em>}
            error={(error) => <p role="alert">{String(error)}</p>}
            className="primary"
            disabled
            aria-label="Download the invoice"
            onClick={(event) => event.preventDefault()}
        />,
        <react.PdfDownload document={input} error="Please try again" />,
        // @ts-expect-error -- it needs a document, or null while there is none.
        <react.PdfDownload fileName="invoice.pdf" />,
        // @ts-expect-error -- it never submits a form.
        <react.PdfDownload document={input} type="submit" />,
    ]
}

export const previews = [
    <react.PdfPreview input={{ number: '1' }} render="/api/preview" />,
    <react.PdfPreview
        input={{ number: '1' }}
        render={({ number }, { request, signal }) =>
            fetch(`/api/preview/${number}?${request}`, { signal })
        }
    />,
    <react.PdfPreview
        input={{ number: '1' }}
        render="/api/preview"
        fallback="Rendering …"
        error={(error) => <p role="alert">{String(error)}</p>}
        onError={console.error}
    />,
    <react.PdfPreview input={{}} render="/api/preview" error="Try again" />,
    // @ts-expect-error -- a URL is text, as in `fetch()` of a route.
    <react.PdfPreview input={{}} render={new URL('https://example.com')} />,
    // @ts-expect-error -- the route needs the data of the document.
    <react.PdfPreview render="/api/preview" />,
]

export const wrongProps = (
    // @ts-expect-error -- the props are checked like in the own runtime.
    <react.Text className={1}>x</react.Text>
)

export const dataWithRowsAndCells = (
    <react.Table
        data={[] as Item[]}
        columns={[
            ...invoiceColumns,
            {
                key: 'name',
                cell: (item) => <react.Cell>{item.name}</react.Cell>,
            },
        ]}
    >
        <react.Row before={0}>
            <react.Cell colSpan={3}>Carried over</react.Cell>
        </react.Row>
    </react.Table>
)
