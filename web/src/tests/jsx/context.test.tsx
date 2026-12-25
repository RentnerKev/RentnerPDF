import { describe, expect, test } from 'bun:test'
import {
    createContext,
    Document,
    Page,
    type PdfNode,
    renderToIr,
    renderToIrSync,
    Text,
    useContext,
} from '../../index.ts'

const Theme = createContext('text-black')

function Label({ children }: { children?: PdfNode }) {
    return <Text className={useContext(Theme)}>{children}</Text>
}

async function TooLate() {
    await Bun.sleep(1)
    return <Text>{useContext(Theme)}</Text>
}

function classNames(pageChildren: PdfNode): (string | undefined)[] {
    const ir = renderToIrSync(
        <Document>
            <Page>{pageChildren}</Page>
        </Document>,
    )
    return (ir.pages[0]?.children ?? []).map((node) => node.className)
}

describe('createContext / useContext', () => {
    test('returns the default value without a provider', () => {
        expect(classNames(<Label>a</Label>)).toEqual(['text-black'])
    })

    test('reads the nearest provider; Provider is an alias', () => {
        expect(
            classNames(
                <Theme value="text-red-600">
                    <Label>outer</Label>
                    <Theme.Provider value="text-blue-600">
                        <Label>inner</Label>
                    </Theme.Provider>
                    <Label>outer again</Label>
                </Theme>,
            ),
        ).toEqual(['text-red-600', 'text-blue-600', 'text-red-600'])
    })

    test('keeps contexts apart', () => {
        const Size = createContext('text-sm')
        function Both() {
            return (
                <Text className={`${useContext(Theme)} ${useContext(Size)}`} />
            )
        }
        expect(
            classNames(
                <Size value="text-lg">
                    <Theme value="text-ink">
                        <Both />
                    </Theme>
                </Size>,
            ),
        ).toEqual(['text-ink text-lg'])
    })

    test('async components read context before the first await', async () => {
        async function Loaded() {
            const className = useContext(Theme)
            await Bun.sleep(1)
            return <Label>{className}</Label>
        }
        const ir = await renderToIr(
            <Document>
                <Theme value="text-green-700">
                    <Page>
                        <Loaded />
                    </Page>
                </Theme>
            </Document>,
        )
        // The children an async component returns still see its providers.
        expect(ir.pages[0]?.children).toEqual([
            { t: 'text', text: 'text-green-700', className: 'text-green-700' },
        ])
    })

    test('useContext after an await fails with a clear message', async () => {
        const error = await renderToIr(
            <Document>
                <Page>
                    <TooLate />
                </Page>
            </Document>,
        ).catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(Error)
        expect(error).toHaveProperty(
            'message',
            'useContext() must be called while a component renders. In an async component, read context before the first await.',
        )
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('in TooLate'),
        )
    })

    test('useContext outside rendering throws', () => {
        expect(() => useContext(Theme)).toThrow(
            'useContext() must be called while a component renders',
        )
    })
})
