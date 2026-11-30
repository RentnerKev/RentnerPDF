// Compile-time checks for the JSX types (tsconfig.type-tests.json). The
// typecheck script runs them with both runtimes: `react-jsxdev` from the
// config and `--jsx react-jsx`.
import {
    type Component,
    createContext,
    Document,
    type DocumentProps,
    type Engine,
    Fragment,
    Page,
    type PageProps,
    type PdfElement,
    type PdfNode,
    renderToIr,
    Text,
    type TextProps,
    useContext,
    View,
    type ViewProps,
} from '../../index.ts'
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

const GenericList = <T,>({
    items,
    label,
}: {
    items: readonly T[]
    label: (item: T) => string
}) => items.map((item) => <Text>{label(item)}</Text>)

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

export const viaJsx: PdfElement = jsx(Document, {
    title: 'Programmatic',
    children: jsx(Page, { children: jsx(Text, { children: 'Hi' }) }),
})

export const rendered = async (engine: Engine): Promise<Uint8Array> =>
    engine.render(invoice)

export const ir = renderToIr(<Customer id={1} />)

// Components are typed by their props; `Component` describes them.
export const heading: Component<{ children?: PdfNode }> = Heading
export const asyncComponent: Component<{ id: number }> = Customer

// @ts-expect-error -- unknown page size.
export const wrongSize = <Page size="B5" />

// @ts-expect-error -- `orientation` is portrait or landscape.
export const wrongOrientation = <Page orientation="sideways" />

// @ts-expect-error -- typed style properties are camelCase CSS names.
export const wrongStyle = <View style={{ colour: 'red' }} />

// @ts-expect-error -- `className` is a string (use clsx/cn for lists).
export const classList = <Text className={['a', 'b']} />

// @ts-expect-error -- `alt` exists on Text only.
export const viewAlt = <View alt="x" />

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
type NonNode<P> = Omit<P, 'children'>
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
