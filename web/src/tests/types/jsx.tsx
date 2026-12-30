// Compile-time checks for the JSX types (tsconfig.type-tests.json). The
// typecheck script runs them with both runtimes: `react-jsxdev` from the
// config and `--jsx react-jsx`.
import {
    Anchor,
    Cell,
    type CellProps,
    type Component,
    createContext,
    document,
    Document,
    type DocumentProps,
    type Engine,
    formatAmount,
    Fragment,
    Image,
    Keep,
    type KeepProps,
    Link,
    Marker,
    numberFormat,
    type NumberTableColumn,
    Page,
    PageBreak,
    PageNumber,
    type PageProps,
    type PageVariantProps,
    type PdfElement,
    type PdfNode,
    pdfResponse,
    previewResponse,
    renderToIr,
    renderToStream,
    Svg,
    Row,
    type RowProps,
    Table,
    type TableColumn,
    type TableProps,
    cell,
    table,
    Text,
    type TextProps,
    TotalPages,
    useContext,
    View,
    type ViewProps,
} from '../../index.ts'
import { customerSchema, labelSchema } from './standard-schema.ts'
import { jsx } from '../../jsx-runtime.ts'

const Theme = createContext({ accent: 'text-brand' })

function Heading({ children }: { children?: PdfNode }) {
    const { accent } = useContext(Theme)
    return (
        <Text role="h1" className={`text-2xl ${accent}`}>
            {children}
        </Text>
    )
}

async function Customer({ id }: { id: number }) {
    const name = await Promise.resolve(`Customer ${id}`)
    return <Text>{name}</Text>
}

function GenericList<T>({
    items,
    label,
}: {
    items: readonly T[]
    label: (item: T) => string
}) {
    return items.map((item) => <Text>{label(item)}</Text>)
}

export const invoice: PdfElement = (
    <Document title="Invoice" author="A" keywords={['a']} lang="de-DE">
        <Page
            size="A4"
            orientation="portrait"
            className="p-page"
            style={{ paddingTop: '15mm' }}
        >
            <Theme value={{ accent: 'text-red-600' }}>
                <Theme.Provider value={{ accent: 'text-blue-600' }}>
                    <Heading>Invoice</Heading>
                </Theme.Provider>
            </Theme>
            <View className="flex gap-4" role="section" lang="en" key="items">
                <Customer id={7} />
                <GenericList items={[1, 2]} label={(item) => `#${item}`} />
                <>
                    <Text alt="Total">{42}</Text>
                </>
                <Fragment>{null}</Fragment>
            </View>
        </Page>
    </Document>
)

export const customSize = <Page size={{ width: 300, height: 200 }} />

const logo = new Uint8Array()

export const withImages = (
    <Page>
        <Image src={logo} alt="Logo" className="w-32 object-contain" />
        <Image src={logo.buffer} style={{ objectPosition: 'top right' }} />
        <PageBreak />
        <Keep withNext className="mt-4">
            <Text>Kept</Text>
            <Image src={logo} role="artifact" />
        </Keep>
    </Page>
)

export const invoiceTable = (
    <Table
        columns={[
            { width: '1fr' },
            {
                width: '30mm',
                align: 'right',
                sum: true,
                format: { minorUnits: 2 },
            },
        ]}
        cellClassName="px-2"
        repeatHeader
        repeatFooter={false}
        runningTotals={{
            carryForwardLabel: 'Übertrag',
            broughtForwardLabel: 'Übertrag',
            className: 'font-bold',
        }}
        className="text-sm"
    >
        <Row header>
            <Cell>Item</Cell>
            <Cell className="align-top">Amount</Cell>
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell rowSpan={1} role="th" lang="de">
                <Text>Coffee</Text>
            </Cell>
            <Cell value={1250} />
        </Row>
        <Row footer>
            <Cell colSpan={2}>{42}</Cell>
        </Row>
    </Table>
)

// @ts-expect-error -- column widths are lengths, `auto` or fractions.
export const wrongColumnWidth = <Table columns={[{ width: true }]} />

// @ts-expect-error -- cell values are numbers in minor units.
export const stringValue = <Cell value="12.50" />

// @ts-expect-error -- `header` marks a row, not a cell.
export const headerCell = <Cell header />

// @ts-expect-error -- images need their bytes.
export const imageWithoutSource = <Image alt="Logo" />

// What a bundler puts into the code is a `string` with a data URL.
export const imageFromDataUrl = <Image src="data:image/png;base64," />

// @ts-expect-error -- image sources are bytes or data URLs, not `URL`s.
export const imageFromUrl = <Image src={new URL('data:')} />

// @ts-expect-error -- an image has no children.
export const imageWithChildren = <Image src={logo}>Caption</Image>

// @ts-expect-error -- a page break takes no props.
export const styledBreak = <PageBreak className="mt-4" />

export const navigation = (
    <Document creator="Billing" creationDate={new Date(0)}>
        <Page>
            <Text role="h1" bookmark={false} id="top">
                Title
            </Text>
            <Svg src="<svg/>" className="w-32" bookmark="Chart" />
            <Svg src={logo} bookmark={{ title: 'Logo', level: 2 }} />
            <Link href="#top" className="underline">
                <Text>
                    Back to <Text role="strong">top</Text>
                </Text>
            </Link>
            <Text>
                <Link src="#end">Skip to the end</Link>
            </Text>
            <Anchor id="end" />
        </Page>
    </Document>
)

// @ts-expect-error -- a link needs its target.
export const linkWithoutHref = <Link>Go</Link>

// @ts-expect-error -- an anchor needs its name.
export const anchorWithoutId = <Anchor />

// @ts-expect-error -- an SVG has no children.
export const svgWithChildren = <Svg src="<svg/>">Caption</Svg>

// @ts-expect-error -- `bookmark: true` is not a title.
export const bookmarkTrue = <Text bookmark>Heading</Text>

export const viaJsx: PdfElement = jsx(Document, {
    title: 'Programmatic',
    children: jsx(Page, { children: jsx(Text, { children: 'Hi' }) }),
})

// PDF bytes are backed by an ArrayBuffer, as `BodyInit` and `BlobPart` require.
export async function rendered(
    engine: Engine,
): Promise<Uint8Array<ArrayBuffer>> {
    return engine.render(invoice)
}

export function synchronous(engine: Engine): Uint8Array<ArrayBuffer> {
    return engine.renderSync(invoice)
}

export const ir = renderToIr(<Customer id={1} />)

// Components are typed by their props; `Component` describes them.
export const heading: Component<{ children?: PdfNode }> = Heading
export const asyncComponent: Component<{ id: number }> = Customer

export const labelPage = <Page size={{ width: '100mm', height: '62mm' }} />
export const namedPages = [<Page size="A6" />, <Page size="Tabloid" />]

// @ts-expect-error -- unknown page size.
export const wrongSize = <Page size="A9" />

// @ts-expect-error -- a page has two edges.
export const oneEdge = <Page size={{ width: '100mm' }} />

export async function answered(
    request: Request,
    engine: Engine,
): Promise<Response> {
    const file = { filename: 'invoice.pdf', download: true }
    pdfResponse(await engine.render(invoice), file) satisfies Response
    pdfResponse(renderToStream(invoice), {
        headers: { 'cache-control': 'no-store' },
    }) satisfies Response
    // @ts-expect-error -- a finished PDF takes no engine.
    void pdfResponse(await engine.render(invoice), { engine })
    // @ts-expect-error -- the bytes, not their promise.
    void pdfResponse(engine.render(invoice))
    // @ts-expect-error -- a request needs the document to render.
    void pdfResponse(request)
    return pdfResponse(request, invoice, {
        ...file,
        engine,
        timeoutMs: 10_000,
    })
}

export async function previewed(
    request: Request,
    engine: Engine,
): Promise<Response> {
    void previewResponse(request, () => invoice)
    // The factories return documents, too, and data can come first.
    void previewResponse(request, async () => document({}, []))
    // @ts-expect-error -- the input is unknown until the route checks it.
    void previewResponse(request, (input) => <Customer id={input.id} />)
    void previewResponse(request, ({ id }) => <Customer id={id} />, {
        schema: customerSchema,
        engine,
    })
    // @ts-expect-error -- the checked value has another type.
    void previewResponse(request, ({ id }) => <Customer id={id} />, {
        schema: labelSchema,
    })
    // @ts-expect-error -- a type alone checks nothing.
    void previewResponse(request, (input: { id: number }) => (
        <Customer id={input.id} />
    ))
    // @ts-expect-error -- a function is no schema.
    void previewResponse(request, () => invoice, { schema: () => true })
    // @ts-expect-error -- a function makes the document from the input.
    void previewResponse(request, invoice)
    // @ts-expect-error -- a preview has no file name.
    void previewResponse(request, () => invoice, { filename: 'a.pdf' })
    return previewResponse(
        request,
        (input) =>
            typeof input === 'number' ? (
                <Customer id={input} />
            ) : (
                new Response('Invalid customer', { status: 400 })
            ),
        { engine, timeoutMs: 10_000, headers: { 'x-own': 'yes' } },
    )
}

const euros = numberFormat('de-DE', 'EUR')
export const amountTable = (
    <Table columns={[{ width: '30mm', format: euros }]} />
)
export const amountText: string = formatAmount(1999, euros)

// @ts-expect-error -- `orientation` is portrait or landscape.
export const wrongOrientation = <Page orientation="sideways" />

// @ts-expect-error -- typed style properties are camelCase CSS names.
export const wrongStyle = <View style={{ colour: 'red' }} />

// @ts-expect-error -- `className` is a string (use clsx/cn for lists).
export const classList = <Text className={['a', 'b']} />

// @ts-expect-error -- roles are the tagged-PDF roles of the node kind.
export const viewRole = <View role="heading" />

// @ts-expect-error -- a cell is a header or data cell.
export const cellRole = <Cell role="figure" />

// @ts-expect-error -- keywords are a list of strings.
export const keywordString = <Document keywords="a, b" />

// @ts-expect-error -- missing required prop of a user component.
export const missingProp = <Customer />

// @ts-expect-error -- wrong prop type of a user component.
export const wrongProp = <Customer id="7" />

// @ts-expect-error -- a provider needs a value of the context's type.
export const wrongContextValue = <Theme value="text-red-600" />

// @ts-expect-error -- RentnerPDF has no intrinsic elements.
export const intrinsic = <div />

// @ts-expect-error -- components return nodes, not arbitrary objects.
export const notAComponent = <NotAComponent />
function NotAComponent() {
    return { node: 'object' }
}

// @ts-expect-error -- jsx() checks props against the component, too.
export const wrongJsxProps = jsx(Text, { className: 1 })

// The prop types are generic over the runtime's node type, so the React
// components (Phase 3) can reuse them with `ReactNode`.
type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false
// Props that hold nodes: children, and a page's header, footer and variants.
type NonNode<P> = Omit<
    P,
    'children' | 'header' | 'footer' | 'first' | 'odd' | 'even' | 'last'
>
export const sharedDocument: Equal<
    NonNode<DocumentProps<PdfNode>>,
    NonNode<DocumentProps<string>>
> = true
export const sharedPage: Equal<
    NonNode<PageProps<PdfNode>>,
    NonNode<PageProps<string>>
> = true
export const sharedView: Equal<
    NonNode<ViewProps<PdfNode>>,
    NonNode<ViewProps<string>>
> = true
export const sharedText: Equal<
    NonNode<TextProps<PdfNode>>,
    NonNode<TextProps<string>>
> = true
export const sharedKeep: Equal<
    NonNode<KeepProps<PdfNode>>,
    NonNode<KeepProps<string>>
> = true
export const sharedTable: Equal<
    NonNode<TableProps<PdfNode>>,
    NonNode<TableProps<string>>
> = true
export const sharedRow: Equal<
    NonNode<RowProps<PdfNode>>,
    NonNode<RowProps<string>>
> = true
export const sharedCell: Equal<
    NonNode<CellProps<PdfNode>>,
    NonNode<CellProps<string>>
> = true

interface Item {
    readonly name: string
    readonly qty: number
    readonly amountCents: number | null
    readonly delivered: Date
}

// Data-driven tables: columns typed against the row type.
const qtyColumn: NumberTableColumn<'qty'> = {
    key: 'qty',
    header: 'Qty',
    width: '15mm',
    align: 'right',
}
const itemColumns: TableColumn<Item>[] = [
    { key: 'name', header: 'Item', width: '1fr' },
    qtyColumn,
    {
        key: 'amountCents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
        sum: true,
        className: 'font-mono',
    },
]

const items: Item[] = []

export const dataTable = (
    <Table
        data={items}
        columns={itemColumns}
        cellClassName="px-2"
        rowClassName="odd:bg-gray-50"
        headerClassName="font-bold"
        totals={{ label: 'Total', className: 'border-t' }}
        runningTotals={{
            carryForwardLabel: 'Übertrag',
            broughtForwardLabel: 'Übertrag',
        }}
        repeatHeader
    />
)

export const dataTableFactory = table({ data: items, columns: itemColumns })

// One word labels the totals row and both running-total rows.
export const labeledDataTables = [
    <Table
        data={items}
        columns={itemColumns}
        totals="Total"
        runningTotals="Subtotal"
    />,
    <Table
        data={items}
        columns={itemColumns}
        runningTotals={{ label: 'Subtotal', className: 'italic' }}
    />,
    <Table
        data={items}
        columns={itemColumns}
        runningTotals={{ label: 'Subtotal', broughtForwardLabel: 'So far' }}
    />,
    table({
        data: items,
        columns: itemColumns,
        totals: 'Total',
        runningTotals: 'Subtotal',
    }),
    table({ columns: [{ sum: true }], runningTotals: { label: 'Subtotal' } }),
]

export const runningTotalsWithoutLabel = (
    // @ts-expect-error -- the rows need a label.
    <Table data={items} columns={itemColumns} runningTotals={{}} />
)
export const runningTotalsWithClasses = (
    <Table
        data={items}
        columns={itemColumns}
        // @ts-expect-error -- classes are no label.
        runningTotals={{ className: 'italic' }}
    />
)
export const runningTotalsWithOneLabel = (
    <Table
        data={items}
        columns={itemColumns}
        // @ts-expect-error -- `label`, or the labels of both rows.
        runningTotals={{ carryForwardLabel: 'Subtotal' }}
    />
)

type NamedItem = Item & { readonly name: 'Sample' }
const namedItemColumns: readonly TableColumn<NamedItem>[] = itemColumns

export const reusableItemColumns: readonly TableColumn<Item>[] =
    namedItemColumns
export const dataTableWithReusedColumns = (
    <Table data={items} columns={namedItemColumns} />
)
export const factoryWithReusedColumns = table({
    data: items,
    columns: namedItemColumns,
})

// @ts-expect-error -- `key` must be a property of the rows.
export const unknownKey = [{ key: 'price' }] satisfies TableColumn<Item>[]

export const summedText = [
    // @ts-expect-error -- text columns cannot be summed.
    { key: 'name', sum: true },
] satisfies TableColumn<Item>[]

// @ts-expect-error -- dates are not cell values; format them as strings.
export const dateColumn = [{ key: 'delivered' }] satisfies TableColumn<Item>[]

// Element rows mix into a data table; a column's `cell` renders a `Cell`.
export const dataWithRowsAndCells = (
    <Table
        data={items}
        columns={[
            {
                key: 'name',
                cell: (item, index) => (
                    <Cell className={index === 0 ? 'font-bold' : undefined}>
                        {item.name} ({item.qty})
                    </Cell>
                ),
            },
            { key: 'amountCents', cell: () => null },
        ]}
        splitRows
    >
        <Row header>
            <Cell colSpan={2}>Order 4711</Cell>
        </Row>
        <Row before={1}>
            <Cell colSpan={2}>Subtotal</Cell>
        </Row>
    </Table>
)

export const typedCellRenderer = [
    {
        key: 'name',
        // @ts-expect-error -- the renderer gets the row type.
        cell: (item: { other: string }) => <Cell>{item.other}</Cell>,
    },
] satisfies TableColumn<Item, PdfNode>[]

const namedItemCells: readonly TableColumn<NamedItem, PdfNode>[] = [
    { key: 'name', cell: (item) => <Cell>{item.name}</Cell> },
]
// @ts-expect-error -- unlike plain columns, callbacks need the declared row type.
export const mismatchedItemCells: readonly TableColumn<Item, PdfNode>[] =
    namedItemCells

export const factoryCellRenderer = table({
    data: items,
    columns: [
        {
            key: 'name',
            cell: (item) => cell({ className: 'italic' }, item.name),
        },
    ],
})

export const factoryCellRendererReturnsCells = table<Item>({
    data: items,
    columns: [
        // @ts-expect-error -- with the factories, `cell` returns `cell()` nodes.
        { key: 'name', cell: (item) => item.name },
    ],
})

export const elementColumnsAreLayoutOnly = (
    // @ts-expect-error -- element table columns have no data keys.
    <Table columns={[{ key: 'name' }]} />
)

export const sharedPageRegions: Equal<
    PageProps<string>['first'],
    PageVariantProps<string> | undefined
> = true
export const regionNodes: Equal<
    PageProps<PdfNode>['header'],
    PdfNode | undefined
> = true

export const templates = (
    <Document>
        <Page
            numbering={{ start: 1, format: 'upper-roman' }}
            header={<Text marker="ignored">Head</Text>}
            footer={
                <Text>
                    <PageNumber /> / <TotalPages scope="section" />{' '}
                    <Marker name="chapter" select="first-except" />
                </Text>
            }
            first={{ header: null }}
            last={{ footer: <Text>End</Text>, letterhead: null }}
        >
            <View marker={{ name: 'customer', value: 'ACME' }} />
            <Text marker={['chapter', { name: 'part' }]}>Intro</Text>
        </Page>
    </Document>
)

// @ts-expect-error -- a view's marker needs a value; only text has one.
export const viewMarkerWithoutValue = <View marker="chapter" />

// Tables, images and SVGs set markers like views.
export const tableMarker = <Table marker={{ name: 'a', value: 'b' }} />
export const imageMarker = (
    <Image src={new Uint8Array()} marker={[{ name: 'a', value: 'b' }]} />
)

// @ts-expect-error -- a table's marker needs a value, like a view's.
export const tableMarkerWithoutValue = <Table marker="chapter" />

export const mirroredPage = <Page mirrorMargins />

// @ts-expect-error -- placeholders take no children.
export const placeholderChildren = <PageNumber>1</PageNumber>

// @ts-expect-error -- the page number formats are the PDF label styles.
export const unknownFormat = <PageNumber format="arabic" />
