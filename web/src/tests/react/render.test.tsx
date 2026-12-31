/** @jsxImportSource react */
// renderToPdf with React semantics: hooks, context, use() and Suspense,
// failures (errors inside and outside Suspense, rejected data, timeouts,
// aborts) and engine errors mapped back to components.
import { beforeAll, describe, expect, test } from 'bun:test'
import * as React from 'react'
import {
    createContext,
    type ReactNode,
    Suspense,
    use,
    useContext,
    useEffect,
    useId,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
} from 'react'
import {
    createEngine,
    document,
    type Engine,
    page,
    RentnerPdfError,
    text,
} from '../../index.ts'
import {
    Document,
    Page,
    renderToPdf,
    renderToPdfDetailed,
    Text,
    View,
} from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'
import { decrypted } from '../engine/decrypted.ts'
import { same } from '../same-bytes.ts'

let engine: Engine

/** React records owner stacks in development builds since 19.1. */
const ownerStacks =
    process.env.NODE_ENV !== 'production' &&
    typeof Reflect.get(React, 'captureOwnerStack') === 'function'

beforeAll(async () => {
    engine = await createEngine({ backend: 'native' })
})

/** The PDF of one page of plain texts, built with the factories. */
function textsPdf(...texts: string[]): Promise<Uint8Array> {
    return engine.render(
        document({}, [
            page(
                {},
                texts.map((value) => text(value)),
            ),
        ]),
    )
}

function OnePage({ children }: { children: ReactNode }) {
    return (
        <Document>
            <Page>{children}</Page>
        </Document>
    )
}

function Lines({ data }: { data: Promise<string[]> }) {
    return use(data).map((line) => <Text key={line}>{line}</Text>)
}

function ignore(): void {}

function caught<T>(promise: Promise<T>): Promise<unknown> {
    return promise.then(
        () => {
            throw new Error('expected a rejection')
        },
        (error: unknown) => error,
    )
}

describe('renderToPdf', () => {
    test('renders the same PDF as the factories', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Text>Hello</Text>
                <Text>World</Text>
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf('Hello', 'World'))).toBe(true)
    })

    test('uses the default engine without options', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Text>Default</Text>
            </OnePage>,
        )
        expect(same(pdf, await textsPdf('Default'))).toBe(true)
    })

    test('renderToPdfDetailed returns warnings and the page count', async () => {
        const result = await renderToPdfDetailed(
            <OnePage>
                <Text className="pading-4">Typo</Text>
            </OnePage>,
            { engine },
        )
        expect(result.pageCount).toBe(1)
        expect(result.warnings).toEqual([
            expect.objectContaining({
                code: 'UNKNOWN_CLASS',
                className: 'pading-4',
                path: 'pages[0].children[0]',
            }),
        ])
    })

    test('protects the PDF with a password', async () => {
        const encryption = { userPassword: 'open' }
        const element = <OnePage>{null}</OnePage>
        for (const pdf of [
            await renderToPdf(element, { engine, encryption }),
            await renderToPdf(element, {
                engine,
                encryption,
                onWarning: ignore,
            }),
            (await renderToPdfDetailed(element, { engine, encryption })).pdf,
        ]) {
            expect(decrypted(pdf, '')).toBeUndefined()
            expect(decrypted(pdf, 'open')).toBeDefined()
        }
        const error = await caught(
            renderToPdf(element, { encryption: { userPassword: '' } }),
        )
        expect(error).toBeInstanceOf(TypeError)
    })

    test('refuses to encrypt PDF/A before the engine renders', async () => {
        const encryption = { userPassword: 'open' }
        // Without a creation date, the engine would refuse the document.
        const error = await caught(
            renderToPdf(<Document standard="pdf-a-3b" />, { encryption }),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'standards',
        })
    })

    test('only engines from createEngine are accepted', async () => {
        await expect(
            renderToPdf(<OnePage>{null}</OnePage>, { engine: {} as Engine }),
        ).rejects.toThrow(
            'options.engine must be an engine created with createEngine()',
        )
    })
})

describe('hooks and context', () => {
    test('useContext and use(Context) see nested providers', async () => {
        const Accent = createContext('text-black')
        function Heading({ children }: { children: string }) {
            return <Text className={useContext(Accent)}>{children}</Text>
        }
        function Note() {
            return <Text className={use(Accent)}>note</Text>
        }
        const pdf = await renderToPdf(
            <Accent value="text-red-600">
                <OnePage>
                    <Heading>Red</Heading>
                    <Accent.Provider value="text-blue-600">
                        <Heading>Blue</Heading>
                        <Note />
                    </Accent.Provider>
                </OnePage>
            </Accent>,
            { engine },
        )
        const expected = await engine.render(
            document({}, [
                page({}, [
                    text({ className: 'text-red-600' }, 'Red'),
                    text({ className: 'text-blue-600' }, 'Blue'),
                    text({ className: 'text-blue-600' }, 'note'),
                ]),
            ]),
        )
        expect(same(pdf, expected)).toBe(true)
    })

    test('state is the initial state, refs and memos work, effects never run', async () => {
        const effects: string[] = []
        function Counter() {
            const [count] = useState(3)
            const ref = useRef('ref')
            const doubled = useMemo(() => count * 2, [count])
            useEffect(() => {
                effects.push('effect')
            })
            useLayoutEffect(() => {
                effects.push('layout effect')
            })
            return <Text>{`${count} ${doubled} ${ref.current}`}</Text>
        }
        const pdf = await renderToPdf(
            <OnePage>
                <Counter />
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf('3 6 ref'))).toBe(true)
        expect(effects).toEqual([])
    })

    test('useId gives unique ids that work as anchors', async () => {
        const ids: string[] = []
        function Section() {
            const id = useId()
            ids.push(id)
            return <View id={id} />
        }
        await renderToPdf(
            <OnePage>
                <Section />
                <Section />
            </OnePage>,
            { engine },
        )
        expect(ids).toHaveLength(2)
        expect(new Set(ids).size).toBe(2)
    })
})

function later<T>(value: T): Promise<T> {
    return new Promise((resolve) => setTimeout(() => resolve(value), 5))
}

function Customer({ name }: { name: Promise<string> }) {
    return <Text>{use(name)}</Text>
}

async function Async() {
    return <Text>{await later('async')}</Text>
}

function Broken(): ReactNode {
    throw new Error('broken component')
}

function Misplaced() {
    return <Text>{'text'}</Text>
}

describe('use() and Suspense', () => {
    test('waits for data inside Suspense without a fallback in the output', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Suspense fallback={<Text>Loading…</Text>}>
                    <Customer name={later('ACME GmbH')} />
                </Suspense>
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf('ACME GmbH'))).toBe(true)
    })

    test('writes a large Suspense boundary in its place', async () => {
        const texts = Array.from(
            { length: 200 },
            (_, index) => `${index} ${'x'.repeat(80)}`,
        )
        const data = Bun.sleep(5).then(() => texts)
        const pdf = await renderToPdf(
            <OnePage>
                <Suspense fallback={<Text>Loading…</Text>}>
                    <Lines data={data} />
                </Suspense>
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf(...texts))).toBe(true)
    })

    test('waits for data without a Suspense boundary', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Customer name={later('Shell')} />
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf('Shell'))).toBe(true)
    })

    test('async function components render (information only; documented: use())', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Async />
            </OnePage>,
            { engine },
        )
        expect(same(pdf, await textsPdf('async'))).toBe(true)
    })
})

describe('failures', () => {
    test('an error outside Suspense rejects with the error and its component stack', async () => {
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <View>
                        <Broken />
                    </View>
                </OnePage>,
                { engine },
            ),
        )
        expect(error).toBeInstanceOf(Error)
        expect((error as Error).message).toBe('broken component')
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('Broken'),
        )
    })

    test('an error inside Suspense rejects instead of rendering the fallback', async () => {
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <Suspense fallback={<Text>Loading…</Text>}>
                        <Broken />
                    </Suspense>
                </OnePage>,
                { engine },
            ),
        )
        expect((error as Error).message).toBe('broken component')
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('Broken'),
        )
    })

    test('a rejected use() promise rejects the render', async () => {
        const failing = Promise.reject(new Error('no customer'))
        failing.catch(() => undefined)
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <Suspense fallback={<Text>Loading…</Text>}>
                        <Customer name={failing} />
                    </Suspense>
                </OnePage>,
                { engine },
            ),
        )
        expect((error as Error).message).toBe('no customer')
    })

    test('timeoutMs aborts a render whose data never arrives', async () => {
        const never = new Promise<string>(() => undefined)
        function Waiting() {
            return <Text>{use(never)}</Text>
        }
        const started = performance.now()
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <Suspense fallback={<Text>Loading…</Text>}>
                        <Waiting />
                    </Suspense>
                </OnePage>,
                { engine, timeoutMs: 50 },
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect((error as Error).message).toContain('within 50 ms')
        expect(performance.now() - started).toBeLessThan(5000)
    })

    test('a timeoutMs beyond the range of setTimeout lets the render finish', async () => {
        const pdf = await renderToPdf(
            <OnePage>
                <Customer name={later('ACME GmbH')} />
            </OnePage>,
            { engine, timeoutMs: 3_000_000_000 },
        )
        expect(same(pdf, await textsPdf('ACME GmbH'))).toBe(true)
    })

    test('an aborted signal rejects with ABORTED and the reason as cause', async () => {
        const never = new Promise<string>(() => undefined)
        function Waiting() {
            return <Text>{use(never)}</Text>
        }
        const controller = new AbortController()
        const rendering = renderToPdf(
            <OnePage>
                <Waiting />
            </OnePage>,
            { engine, signal: controller.signal },
        )
        const reason = new Error('request closed')
        setTimeout(() => controller.abort(reason), 10)
        const error = await caught(rendering)
        expect(error).toMatchObject({ code: 'ABORTED', cause: reason })
    })

    test('an already aborted signal rejects before React renders', async () => {
        let rendered = false
        function Probe() {
            rendered = true
            return <Text>x</Text>
        }
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <Probe />
                </OnePage>,
                { engine, signal: AbortSignal.abort() },
            ),
        )
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(rendered).toBe(false)
    })

    test('timeoutMs must be a non-negative number', async () => {
        await expect(
            renderToPdf(<OnePage>{null}</OnePage>, { engine, timeoutMs: -1 }),
        ).rejects.toThrow(RangeError)
    })

    test('the engine rejects incomplete markup', async () => {
        // React 19.3's output for an aborted render with a pending boundary.
        const markup = new TextEncoder().encode(
            '<rpdf-document><rpdf-page><!--$?--><template id="B:0"></template><rpdf-text>Loading…</rpdf-text><!--/$--></rpdf-page></rpdf-document><script>$RC("B:0")</script>',
        )
        const { internalsOf } = await import('../../engine/markup.ts')
        const error = await caught(
            internalsOf(engine).backend.renderMarkup({ markup, assets: [] }),
        )
        expect((error as Error).message).toStartWith('INCOMPLETE_RENDER:')
    })

    test('tree errors name the component and the IR path', async () => {
        const error = await caught(
            renderToPdf(
                <Document>
                    <Page>
                        <View>
                            {'loose text'}
                            <Misplaced />
                        </View>
                    </Page>
                </Document>,
                { engine },
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: expect.stringContaining('pages[0].children[0]'),
        })
        expect((error as Error).message).toContain('Text must be inside <Text>')
    })

    test('engine errors at an IR path get the owner stack of that element', async () => {
        // Bun's stack format leaves React's owner stacks of nested owners
        // empty, so this case uses elements without an owner component; the
        // Node.js smoke test (tests/e2e/scripts/react-smoke.ts) checks a
        // component owner.
        const error = await caught(
            renderToPdf(
                <OnePage>
                    <Text id="terms">Terms</Text>
                    <View id="terms" />
                </OnePage>,
                { engine },
            ),
        )
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].children[1].id',
        })
        if (!ownerStacks) {
            expect(error).not.toHaveProperty('componentStack')
            return
        }
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('View'),
        )
        expect(
            (error as { componentStack: string }).componentStack,
        ).not.toContain('Text')
    })

    test('renderToMarkup records owner stacks only in development builds of React 19.1+', async () => {
        const { registry } = await renderToMarkup(
            <OnePage>
                <Text>x</Text>
            </OnePage>,
        )
        expect(registry.hasStacks).toBe(ownerStacks)
    })
})
