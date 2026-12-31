/** @jsxImportSource react */
// Documents of React components on the page: React writes the markup there, and
// the worker renders it, with the bytes and errors of `renderToPdf()`.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import * as React from 'react'
import {
    createContext,
    type ReactNode,
    Suspense,
    use,
    useContext,
    useEffect,
    useMemo,
} from 'react'
import { flushSync } from 'react-dom'
import {
    createEngine,
    createWorkerEngine,
    type Engine,
    RentnerPdfError,
    serveRenderWorker,
    type WorkerEngine,
} from '../../index.ts'
import {
    Document,
    Image,
    Page,
    renderToPdfDetailed,
    Table,
    Text,
    usePdf,
    type UsePdfState,
} from '../../react.ts'
import { renderReactDocument } from '../../react/browser-render.ts'
import { WORKER_PROTOCOL } from '../../worker/protocol.ts'
import { decrypted } from '../engine/decrypted.ts'
import { fixture, notoSans } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'
import { recordingPort } from '../worker/fakes.ts'
import { withReactRoot } from './client-root.ts'

const development = process.env.NODE_ENV !== 'production'
// Only the development build of React has act(), so it is no import by name.
const { act } = React
const clientTest = test.skipIf(!development)

let worker: WorkerEngine
let page: Engine

beforeAll(async () => {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    ;[worker, page] = await Promise.all([
        createWorkerEngine({ worker: channel.port1, fonts: [notoSans] }),
        createEngine({ backend: 'wasm', fonts: [notoSans] }),
    ])
})
afterAll(() => Promise.all([worker.close(), page.close()]))

const Currency = createContext('EUR')
const logo = fixture('images/rgb.png')

interface Line {
    readonly name: string
    readonly total: number
}

function Lines({ data }: { readonly data: Promise<readonly Line[]> }) {
    const currency = useContext(Currency)
    const lines = use(data)
    const total = useMemo(
        () => lines.reduce((sum, line) => sum + line.total, 0),
        [lines],
    )
    return (
        <>
            <Table
                data={lines}
                columns={[
                    { key: 'name', header: 'Item' },
                    { key: 'total', header: 'Total', align: 'right' },
                ]}
            />
            <Text>{`${total} ${currency}`}</Text>
        </>
    )
}

function Invoice({ data }: { readonly data: Promise<readonly Line[]> }) {
    return (
        <Currency value="CHF">
            <Document title="Invoice" creationDate="2026-01-02T03:04:05Z">
                <Page className="p-8">
                    <Image src={logo} className="w-24" alt="Logo" />
                    <Suspense fallback={<Text>Loading …</Text>}>
                        <Lines data={data} />
                    </Suspense>
                    <Text className="pading-4">Thank you</Text>
                </Page>
            </Document>
        </Currency>
    )
}

/** The lines of an invoice as a request brings them. */
async function loadLines(): Promise<readonly Line[]> {
    await Bun.sleep(5)
    // Above the size at which React writes a Suspense boundary later.
    return Array.from({ length: 300 }, (_, index) => ({
        name: `Item ${index} with a longer description of the service`,
        total: index,
    }))
}

function OnePage({ children }: { readonly children: ReactNode }) {
    return (
        <Document>
            <Page>{children}</Page>
        </Document>
    )
}

describe('a document of React components on the page', () => {
    test('has the bytes and warnings of renderToPdf()', async () => {
        const inWorker = await renderReactDocument(
            <Invoice data={loadLines()} />,
            worker,
            {},
        )
        const expected = await renderToPdfDetailed(
            <Invoice data={loadLines()} />,
            { engine: page },
        )
        expect(same(inWorker.pdf, expected.pdf)).toBe(true)
        expect(inWorker.pageCount).toBe(expected.pageCount)
        expect(inWorker.warnings).toEqual(expected.warnings)
        expect(inWorker.warnings).toHaveLength(1)
        // The worker got a copy.
        expect(logo.byteLength).toBeGreaterThan(0)
    })

    test('renders with an engine on the page, too', async () => {
        const element = (
            <OnePage>
                <Text>Hello</Text>
            </OnePage>
        )
        const [onPage, inWorker] = await Promise.all([
            renderReactDocument(element, page, {}),
            renderReactDocument(element, worker, {}),
        ])
        expect(same(onPage.pdf, inWorker.pdf)).toBe(true)
    })

    test('takes the options of a render', async () => {
        const stages: string[] = []
        const { pdf } = await renderReactDocument(
            <OnePage>
                <Text>Secret</Text>
            </OnePage>,
            worker,
            {
                encryption: { userPassword: 'letmein' },
                onProgress: ({ stage }) => void stages.push(stage),
            },
        )
        expect(stages.at(-1)).toBe('done')
        expect(decrypted(pdf, 'letmein')).toBeDefined()
    })

    test('names unknown properties and failing elements by their path', async () => {
        const misspelled = { classname: 'p-4' }
        const { warnings } = await renderReactDocument(
            <OnePage>
                <Text {...misspelled}>Hello</Text>
            </OnePage>,
            worker,
            {},
        )
        if (development)
            expect(warnings).toEqual([
                expect.objectContaining({
                    code: 'UNKNOWN_PROPERTY',
                    path: 'pages[0].children[0]',
                }),
            ])

        const error = await settle(
            renderReactDocument(
                <OnePage>
                    <Image src={new Uint8Array([1, 2, 3])} alt="Broken" />
                </OnePage>,
                worker,
                {},
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ path: 'pages[0].children[0]' })
    })

    test('a component that throws fails with its own error and stack', async () => {
        const reason = new Error('no such customer')
        function Customer(): ReactNode {
            throw reason
        }
        const error = await settle(
            renderReactDocument(
                <OnePage>
                    <Suspense fallback={<Text>Loading …</Text>}>
                        <Customer />
                    </Suspense>
                </OnePage>,
                worker,
                {},
            ),
        )
        expect(error).toBe(reason)
        expect(Reflect.get(reason, 'componentStack')).toContain('Customer')
    })

    test('stops with its signal while React waits for data', async () => {
        const controller = new AbortController()
        const rendering = settle(
            renderReactDocument(
                <Invoice data={new Promise(() => undefined)} />,
                worker,
                { signal: controller.signal },
            ),
        )
        await Bun.sleep(5)
        controller.abort()
        expect(await rendering).toMatchObject({ code: 'ABORTED' })
    })

    clientTest('leaves the contexts of the page alone', async () => {
        // `renderToPdf()` has a renderer of its own, which keeps its contexts.
        const Theme = createContext('page')
        const seen: string[] = []
        function ThemeName() {
            return useContext(Theme)
        }
        /** Text that waits, before and after a component of the package. */
        function Waiting({ data }: { readonly data: Promise<string>[] }) {
            seen.push(useContext(Theme))
            return data.map(use).join(', ')
        }
        const data = Array.from({ length: 4 }, () =>
            Promise.withResolvers<string>(),
        )
        const [first, second, third, last] = data.map(({ promise }) => promise)
        function Letter() {
            const name = Waiting({ data: [first!, second!] })
            return (
                <OnePage>
                    <Text>{name}</Text>
                    <Text>
                        <Waiting data={[third!, last!]} />
                    </Text>
                </OnePage>
            )
        }
        await withReactRoot(async (root, container) => {
            /** What a component of the page without a provider reads now. */
            function themeOfPage(): string {
                // React skips a component that nothing has changed.
                flushSync(() => root.render(<ThemeName key={seen.length} />))
                return container.textContent
            }
            const rendering = renderReactDocument(
                <Theme value="document">
                    <Letter />
                </Theme>,
                worker,
                {},
            )
            for (const { resolve } of data) {
                // eslint-disable-next-line no-await-in-loop -- one step after the other
                await Bun.sleep(5)
                expect(themeOfPage()).toBe('page')
                resolve('Example')
            }
            expect((await rendering).pageCount).toBe(1)
            expect(themeOfPage()).toBe('page')
        })
        expect(new Set(seen)).toEqual(new Set(['document']))
        expect(seen.length).toBeGreaterThan(4)
    })

    test('explains an engine that cannot render it', async () => {
        const element = <OnePage>Hello</OnePage>
        const wrapped = { ...worker }
        expect(
            await settle(renderReactDocument(element, wrapped, {})),
        ).toMatchObject({
            message:
                'A document of React components needs an engine of createWorkerEngine() or createEngine(), but `engine` is another object',
        })

        // The answer of a worker from before version 1.5.0.
        const port = recordingPort()
        const opening = createWorkerEngine({ worker: port })
        port.deliver({
            protocol: WORKER_PROTOCOL,
            type: 'ready',
            id: port.posted[0]?.id,
            version: '1.4.0',
            themeWarnings: [],
        })
        expect(
            await settle(
                renderReactDocument(
                    <OnePage>
                        <Text>Hello</Text>
                    </OnePage>,
                    await opening,
                    {},
                ),
            ),
        ).toMatchObject({
            message:
                'the render worker has version 1.4.0, which cannot render React components: update its script',
        })
    })
})

clientTest('usePdf() renders React components once per change', async () => {
    let renders = 0
    function Greeting({ name }: { readonly name: string }) {
        renders += 1
        return (
            <OnePage>
                <Text>{`Hello ${name}`}</Text>
            </OnePage>
        )
    }
    let actual: UsePdfState | undefined
    function Probe({ name }: { readonly name: string }) {
        const { state } = usePdf(<Greeting name={name} />, {
            engine: worker,
            debounceMs: 0,
        })
        useEffect(() => {
            actual = state
        }, [state])
        return null
    }
    await withReactRoot(async (root) => {
        async function show(name: string): Promise<UsePdfState | undefined> {
            await act(() => root.render(<Probe name={name} />))
            for (let turn = 0; turn < 100 && actual?.status !== 'done'; turn++)
                // eslint-disable-next-line no-await-in-loop -- Waits for the render.
                await act(() => Bun.sleep(5))
            return actual
        }
        const first = await show('Ada')
        expect(first).toMatchObject({ status: 'done', pageCount: 1 })
        const once = renders
        expect(await show('Ada')).toBe(first)
        expect(renders).toBe(once)

        const second = await show('Grace')
        expect(second).toMatchObject({ status: 'done', pageCount: 1 })
        expect(renders).toBeGreaterThan(once)
        expect(same(second!.pdf!, first!.pdf!)).toBe(false)
    })
})
