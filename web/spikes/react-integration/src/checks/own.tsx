/** @jsxImportSource @rentnerkev/pdf */
import { loadAddon } from '../native/addon.ts'
import {
    createContext,
    Document,
    Page,
    type PdfNode,
    renderToIr,
    Text,
    useContext,
    View,
} from '../own/index.ts'
import { type Check, collectKey, delay, runChecks, texts } from './result.ts'

async function irOf(element: PdfNode): Promise<unknown> {
    const { ir, assets } = await renderToIr(element)
    return JSON.parse(
        loadAddon().decodeIrJsonToJson(JSON.stringify(ir), assets),
    )
}

function doc(children: PdfNode): PdfNode {
    return (
        <Document title="Checks">
            <Page>{children}</Page>
        </Document>
    )
}

async function rejection(promise: Promise<unknown>): Promise<unknown> {
    try {
        await promise
    } catch (error) {
        return error
    }
    throw new Error('expected the render to reject')
}

const Theme = createContext({ accent: 'text-brand' })

function Heading({ children }: { children?: PdfNode }) {
    const theme = useContext(Theme)
    return <Text className={theme.accent}>{children}</Text>
}

async function AsyncCustomer({ id }: { id: number }) {
    const theme = useContext(Theme) // before the first await: allowed
    const customer = await delay(10, { name: `Customer ${id}` })
    return <Text className={theme.accent}>{customer.name}</Text>
}

async function LateContext() {
    await delay(1, null)
    return <Text>{useContext(Theme).accent}</Text>
}

function Crash(): PdfNode {
    throw new Error('sync failure')
}

function Wrapper({ children }: { children?: PdfNode }) {
    return <View>{children}</View>
}

async function AsyncCrash(): Promise<never> {
    await delay(1, null)
    throw new Error('async failure')
}

let calls = 0
function Counted() {
    calls++
    return <Text>counted</Text>
}

const checks: Record<string, Check> = {
    'lazy elements: components run inside render()': async () => {
        calls = 0
        const element = doc(<Counted />)
        const before = calls
        await renderToIr(element)
        return {
            ok: before === 0 && calls === 1,
            detail: `before ${before}, after ${calls}`,
        }
    },
    'async components and promise children': async () => {
        const ir = await irOf(
            doc(
                <>
                    <AsyncCustomer id={1} />
                    <Text>{delay(5, 'promise child')}</Text>
                    <AsyncCustomer id={2} />
                </>,
            ),
        )
        const allTexts = texts(ir)
        const expected = ['Customer 1', 'promise child', 'Customer 2']
        return {
            ok: JSON.stringify(allTexts) === JSON.stringify(expected),
            detail: `texts in order ${JSON.stringify(allTexts)}`,
        }
    },
    'createContext/useContext with nested providers': async () => {
        const ir = await irOf(
            doc(
                <>
                    <Heading>default</Heading>
                    <Theme value={{ accent: 'text-red-600' }}>
                        <Heading>outer</Heading>
                        <Theme.Provider value={{ accent: 'text-green-600' }}>
                            <AsyncCustomer id={3} />
                        </Theme.Provider>
                    </Theme>
                </>,
            ),
        )
        const classes = collectKey(ir, 'cls')
        const expected = ['text-brand', 'text-red-600', 'text-green-600']
        return {
            ok: JSON.stringify(classes) === JSON.stringify(expected),
            detail: `classes ${JSON.stringify(classes)}`,
        }
    },
    'useContext after await fails with a clear error': async () => {
        const error = await rejection(irOf(doc(<LateContext />)))
        return {
            ok:
                error instanceof Error &&
                error.message.includes('before the first await'),
            detail: String(error),
        }
    },
    'errors carry a component stack (sync and async)': async () => {
        const sync = (await rejection(
            irOf(
                doc(
                    <Wrapper>
                        <Crash />
                    </Wrapper>,
                ),
            ),
        )) as Error & { componentStack?: string }
        const late = (await rejection(irOf(doc(<AsyncCrash />)))) as Error & {
            componentStack?: string
        }
        const ok =
            sync.message === 'sync failure' &&
            (sync.componentStack ?? '').includes('in Crash\n    in Wrapper') &&
            late.message === 'async failure' &&
            (late.componentStack ?? '').includes('in AsyncCrash')
        return {
            ok,
            detail: `sync stack ${JSON.stringify(sync.componentStack)}, async stack ${JSON.stringify(late.componentStack)}`,
        }
    },
}

export function runOwnChecks() {
    return runChecks('own', checks)
}
