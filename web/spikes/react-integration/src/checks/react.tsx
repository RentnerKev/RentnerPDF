import {
    createContext,
    createElement,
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
    version,
} from 'react'
import * as ReactDomStatic from 'react-dom/static'
import { loadAddon } from '../native/addon.ts'
import {
    Document,
    Image,
    Page,
    ReactRenderError,
    renderToMarkup,
    resolveStreamMode,
    Table,
    Text,
    View,
} from '../react/index.ts'
import { ledgerColumns, ledgerRows, logoBytes } from '../scenarios/data.ts'
import { type Check, collectKey, delay, runChecks, texts } from './result.ts'

const decoder = new TextDecoder()

type Prerender = (
    node: ReactNode,
    options: object,
) => Promise<{ prelude: unknown }>

async function irOf(element: ReactNode): Promise<unknown> {
    const { markup, registry } = await renderToMarkup(element)
    const json = loadAddon().parseMarkupToJson(
        markup,
        registry.sideChannel(),
        registry.assets,
    )
    return JSON.parse(json)
}

function doc(children: ReactNode): ReactNode {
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

function Heading({ children }: { children: ReactNode }) {
    const theme = useContext(Theme)
    return <Text className={theme.accent}>{children}</Text>
}

function UseHeading() {
    const theme = use(Theme)
    return <Text className={theme.accent}>use</Text>
}

let memoCalls = 0
let effectRuns = 0

function Totals({ items }: { items: readonly number[] }) {
    const total = useMemo(() => {
        memoCalls++
        return items.reduce((sum, item) => sum + item, 0)
    }, [items])
    const [label] = useState(() => 'Total')
    const renders = useRef(0)
    renders.current++
    const id = useId()
    useEffect(() => {
        effectRuns++
    })
    useLayoutEffect(() => {
        effectRuns++
    })
    return (
        <View id={id}>
            <Text>
                {label}: {total}
            </Text>
        </View>
    )
}

function Customer({ promise }: { promise: Promise<{ name: string }> }) {
    const customer = use(promise)
    return <Text>{customer.name}</Text>
}

function Boom(): ReactNode {
    throw new Error('boom from component')
}

const never = new Promise<{ name: string }>(() => {})

async function AsyncComponent() {
    const value = await delay(5, 'async component value')
    return <Text>{value}</Text>
}

function captureConsoleErrors<T>(
    run: () => Promise<T>,
): Promise<{ value: T; errors: string[] }> {
    const original = console.error
    const errors: string[] = []
    console.error = (...args: unknown[]) => {
        errors.push(args.map(String).join(' '))
    }
    return run()
        .then((value) => ({ value, errors }))
        .finally(() => {
            console.error = original
        })
}

const checks: Record<string, Check> = {
    'useContext and use(Context) with nested providers': async () => {
        const ir = await irOf(
            doc(
                <>
                    <Heading>default</Heading>
                    <Theme value={{ accent: 'text-red-600' }}>
                        <Heading>outer</Heading>
                        <Theme.Provider value={{ accent: 'text-green-600' }}>
                            <UseHeading />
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
    'useMemo, useState, useRef, useId; effects never run': async () => {
        memoCalls = 0
        effectRuns = 0
        const items = [1, 2, 3]
        const { value: ir, errors } = await captureConsoleErrors(() =>
            irOf(
                doc(
                    <>
                        <Totals items={items} />
                        <Totals items={items} />
                    </>,
                ),
            ),
        )
        const ids = collectKey(ir, 'id') as string[]
        const allTexts = texts(ir)
        const ok =
            memoCalls === 2 &&
            effectRuns === 0 &&
            ids.length === 2 &&
            ids[0] !== ids[1] &&
            ids.every((id) => id.length > 0) &&
            allTexts.filter((text) => text === 'Total: 6').length === 2 &&
            errors.length === 0
        return {
            ok,
            detail: `memo ${memoCalls}, effects ${effectRuns}, ids ${JSON.stringify(ids)}, console.error ${errors.length}`,
        }
    },
    'use() inside Suspense waits for async data': async () => {
        const ir = await irOf(
            doc(
                <Suspense fallback={<Text>loading</Text>}>
                    <Customer
                        promise={delay(15, { name: 'Sample Customer AG' })}
                    />
                </Suspense>,
            ),
        )
        const allTexts = texts(ir)
        return {
            ok:
                allTexts.includes('Sample Customer AG') &&
                !allTexts.includes('loading'),
            detail: `texts ${JSON.stringify(allTexts)}`,
        }
    },
    'use() without a Suspense boundary waits (shell)': async () => {
        const ir = await irOf(
            doc(<Customer promise={delay(10, { name: 'Shell Customer' })} />),
        )
        const allTexts = texts(ir)
        return {
            ok: allTexts.includes('Shell Customer'),
            detail: `texts ${JSON.stringify(allTexts)}`,
        }
    },
    'error outside Suspense rejects with the original error': async () => {
        const error = await rejection(irOf(doc(<Boom />)))
        const ok =
            error instanceof ReactRenderError &&
            error.message === 'boom from component'
        return {
            ok,
            detail: `${String(error)}; componentStack ${JSON.stringify((error as ReactRenderError).componentStack?.trim().split('\n')[0] ?? null)}`,
        }
    },
    'error inside Suspense rejects instead of a silent fallback': async () => {
        const error = await rejection(
            irOf(
                doc(
                    <Suspense fallback={<Text>fallback</Text>}>
                        <Boom />
                    </Suspense>,
                ),
            ),
        )
        return {
            ok:
                error instanceof ReactRenderError &&
                error.message === 'boom from component',
            detail: String(error),
        }
    },
    'rejected use() promise rejects the render': async () => {
        const failing = Promise.reject(new Error('data source failed'))
        failing.catch(() => {})
        const error = await rejection(
            irOf(
                doc(
                    <Suspense fallback={<Text>fallback</Text>}>
                        <Customer promise={failing} />
                    </Suspense>,
                ),
            ),
        )
        return {
            ok:
                error instanceof ReactRenderError &&
                error.message === 'data source failed',
            detail: String(error),
        }
    },
    'timeout aborts a hanging render': async () => {
        const started = performance.now()
        const error = await rejection(
            renderToMarkup(
                doc(
                    <Suspense fallback={<Text>fallback</Text>}>
                        <Customer promise={never} />
                    </Suspense>,
                ),
                { timeoutMs: 50 },
            ),
        )
        const elapsed = performance.now() - started
        return {
            ok: error instanceof ReactRenderError && elapsed < 2000,
            detail: `${String(error)} after ${elapsed.toFixed(0)} ms`,
        }
    },
    'Rust rejects markup of an aborted render (defense in depth)': async () => {
        const controller = new AbortController()
        setTimeout(() => controller.abort(new Error('aborted')), 20)
        const element = doc(
            <Suspense fallback={<Text>fallback</Text>}>
                <Customer promise={never} />
            </Suspense>,
        )
        const api = ReactDomStatic as unknown as {
            prerender?: Prerender
            prerenderToNodeStream?: Prerender
        }
        const options = { signal: controller.signal, onError() {} }
        let markup: Uint8Array
        if (resolveStreamMode() === 'web') {
            const { prelude } = await (api.prerender as Prerender)(
                element,
                options,
            )
            markup = new Uint8Array(
                await new Response(prelude as ReadableStream).arrayBuffer(),
            )
        } else {
            const { prelude } = await (api.prerenderToNodeStream as Prerender)(
                element,
                options,
            )
            const chunks: Uint8Array[] = []
            for await (const chunk of prelude as AsyncIterable<Uint8Array>)
                chunks.push(chunk)
            markup = new Uint8Array(Buffer.concat(chunks))
        }
        const text = decoder.decode(markup)
        const marker = /<!--\$[!?]-->/.exec(text)?.[0] ?? 'none'
        let message = 'parsed without error'
        try {
            loadAddon().parseMarkup(markup, '', [])
        } catch (error) {
            message = error instanceof Error ? error.message : String(error)
        }
        return {
            ok: message.includes('INCOMPLETE_RENDER'),
            detail: `React ${version} marker ${marker}, script ${text.includes('<script')}; Rust: ${message}`,
        }
    },
    'registry: assets deduplicated, table data outside the markup':
        async () => {
            const logo = logoBytes(2048)
            const rows = ledgerRows(1000)
            const { markup, registry } = await renderToMarkup(
                doc(
                    <>
                        <Image src={logo} alt="a" />
                        <Image src={logo} alt="b" />
                        <Table data={rows} columns={ledgerColumns} />
                    </>,
                ),
            )
            const side = registry.sideChannel()
            const ok =
                registry.assets.length === 1 &&
                markup.byteLength < 2048 &&
                side.length > 50_000
            return {
                ok,
                detail: `assets ${registry.assets.length}, markup ${markup.byteLength} B, side channel ${side.length} B`,
            }
        },
    'non-primitive props are dropped on custom elements': async () => {
        const { markup } = await renderToMarkup(
            createElement('rpdf-document', {
                title: 'kept',
                count: 3,
                flagged: true,
                object: { a: 1 },
                list: [1, 2],
                callback: () => 1,
            }),
        )
        const text = decoder.decode(markup)
        const ok =
            text.includes('title="kept"') &&
            text.includes('count="3"') &&
            !text.includes('object=') &&
            !text.includes('callback=')
        return { ok, detail: text }
    },
    'async function components (info)': async () => {
        try {
            const { value: ir, errors } = await captureConsoleErrors(() =>
                irOf(doc(createElement(AsyncComponent as never))),
            )
            return {
                ok: true,
                info: true,
                detail: `rendered: ${JSON.stringify(texts(ir))}; console.error: ${JSON.stringify(errors.map((error) => error.slice(0, 120)))}`,
            }
        } catch (error) {
            return {
                ok: true,
                info: true,
                detail: `not supported: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`,
            }
        }
    },
}

export function runReactChecks() {
    return runChecks('react', checks)
}
