import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    Document,
    document,
    Fragment,
    Link,
    Note,
    Page,
    page,
    PageNumber,
    type PdfNode,
    RentnerPdfError,
    renderToIr,
    renderToIrSync,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import { evaluateSync } from '../../jsx/evaluate.ts'

const testLines = readFileSync(import.meta.path, 'utf8').split(/\r?\n/)

/** Line of the JSX tag that carries `marker`, for source location checks. */
function lineOf(marker: string): number {
    return testLines.findIndex((line) => line.includes(marker)) + 1
}

function caught(run: () => unknown): unknown {
    try {
        run()
    } catch (error) {
        return error
    }
    throw new Error('expected an error')
}

async function rejected(promise: Promise<unknown>): Promise<unknown> {
    return promise.then(
        () => {
            throw new Error('expected a rejection')
        },
        (error: unknown) => error,
    )
}

async function delay<T>(value: T, ms = 1): Promise<T> {
    await Bun.sleep(ms)
    return value
}

// Test components are function declarations: Bun does not infer a name for
// every arrow function, and component stacks show names.
function Rows({ count }: { count: number }): PdfNode {
    return Array.from({ length: count }, (_, index) => (
        <Text>{`Row ${index + 1}`}</Text>
    ))
}

function Amount({ cents }: { cents: number }): PdfNode {
    return (cents / 100).toFixed(2)
}

async function Customer({ id }: { id: number }) {
    const name = await delay(`Customer ${id}`)
    return (
        <View>
            <Text>{name}</Text>
            <Text>{delay('pending text')}</Text>
        </View>
    )
}

async function Invoice() {
    return (
        <Document title={await delay('Invoice')}>
            <Page>
                <Customer id={7} />
                {delay(<Text>from a promise</Text>)}
            </Page>
        </Document>
    )
}

async function Loader() {
    return <Text>late</Text>
}

async function Fails(): Promise<never> {
    await delay(undefined)
    throw new Error('lookup failed')
}

function Section() {
    return (
        <View>
            <Fails />
        </View>
    )
}

function NeverEvaluated() {
    return <Text>never evaluated</Text>
}

async function Late(): Promise<never> {
    await delay(undefined, 5)
    throw new Error('late failure')
}

async function Reference() {
    await delay(undefined)
    return (
        <Link src="#terms" className="underline">
            <Text role="em" style={{ color: '#155' }}>
                the terms
            </Text>
        </Link>
    )
}

describe('renderToIr', () => {
    test('evaluates JSX to the same IR as the factories', () => {
        const items = ['Coffee', 'Tea']
        const ir = renderToIrSync(
            <Document title="Report" lang="de-DE" keywords={['a', 'b']}>
                <Page size="A4" className="p-page">
                    <View className="flex gap-4" role="section">
                        <Text className="font-bold">Items</Text>
                        {items.map((item) => (
                            <Text key={item}>{item}</Text>
                        ))}
                    </View>
                </Page>
            </Document>,
        )
        expect(ir).toEqual(
            document({ title: 'Report', lang: 'de-DE', keywords: ['a', 'b'] }, [
                page({ size: 'A4', className: 'p-page' }, [
                    view({ className: 'flex gap-4', role: 'section' }, [
                        text({ className: 'font-bold' }, 'Items'),
                        text('Coffee'),
                        text('Tea'),
                    ]),
                ]),
            ]),
        )
    })

    test('preserves nested inline runs and fields through async components', async () => {
        const ir = await renderToIr(
            <Document>
                <Page>
                    <Text>
                        {'See '}
                        <Fragment>
                            <Text role="strong" lang="de" className="font-bold">
                                <Reference />
                                {' on page '}
                                <PageNumber />
                            </Text>
                        </Fragment>
                        .
                    </Text>
                    <Link href="#terms" src="#other">
                        <Text>Block link</Text>
                    </Link>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]?.children).toEqual([
            {
                t: 'text',
                text: [
                    'See ',
                    {
                        t: 'span',
                        role: 'strong',
                        lang: 'de',
                        className: 'font-bold',
                        text: [
                            {
                                t: 'span',
                                href: '#terms',
                                className: 'underline',
                                text: [
                                    {
                                        t: 'span',
                                        role: 'em',
                                        style: { color: '#155' },
                                        text: 'the terms',
                                    },
                                ],
                            },
                            ' on page ',
                            { t: 'pageNumber' },
                        ],
                    },
                    '.',
                ],
            },
            { t: 'view', href: '#terms', children: [text('Block link')] },
        ])
    })

    test('an inline run keeps its source at its nested IR path', () => {
        const { locate } = evaluateSync(
            <Document>
                <Page>
                    <Text>
                        {'Look '}
                        <Text role="em">
                            <Link href="#read" className="source-marker">
                                here
                            </Link>
                        </Text>
                    </Text>
                </Page>
            </Document>,
        )
        expect(
            locate?.('pages[0].children[0].text[1].text[0].href'),
        ).toMatchObject({
            fileName: import.meta.path,
            lineNumber: lineOf('className="source-marker"'),
        })
    })

    test('a note in a text keeps its source', () => {
        const { locate } = evaluateSync(
            <Document>
                <Page>
                    <Text>
                        {'Total '}
                        <Note color="#112233" title="note-marker">
                            Check
                        </Note>
                    </Text>
                </Page>
            </Document>,
        )
        expect(locate?.('pages[0].children[0].text[1].color')).toMatchObject({
            fileName: import.meta.path,
            lineNumber: lineOf('title="note-marker"'),
        })
    })

    test('flattens fragments, arrays and function components', () => {
        const ir = renderToIrSync(
            <Document>
                <>
                    <Page>
                        <Fragment>
                            <Rows count={2} />
                        </Fragment>
                        {[<Text>Last</Text>]}
                    </Page>
                </>
            </Document>,
        )
        expect(ir.pages[0]?.children).toEqual([
            text('Row 1'),
            text('Row 2'),
            text('Last'),
        ])
    })

    test('a component inheriting host properties still evaluates its own body', () => {
        const content = 'Custom text'
        function Inherited() {
            return <Text>{content}</Text>
        }
        Object.setPrototypeOf(Inherited, Text)
        const result = renderToIrSync(
            <Document>
                <Page>
                    <Inherited />
                </Page>
            </Document>,
        )
        expect(result).toEqual(document({}, [page({}, [text(content)])]))
    })

    test('concatenates text children and skips empty values', () => {
        const name = 'Kim'
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Text>
                        Hello {name}, you owe <Amount cents={1250} /> € for {3}{' '}
                        items{false}
                        {null}
                        {undefined}
                    </Text>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]?.children).toEqual([
            text('Hello Kim, you owe 12.50 € for 3 items'),
        ])
    })

    test('ignores whitespace-only text between boxes', () => {
        const ir = renderToIrSync(
            <Document>
                {' '}
                <Page>
                    {' '}
                    <View> </View>
                </Page>
            </Document>,
        )
        expect(ir).toEqual(document({}, [page({}, [view()])]))
    })

    test('omits props that are not set', () => {
        const ir = renderToIrSync(
            <Document title={undefined}>
                <Page className={undefined}>
                    <Text alt={undefined} />
                </Page>
            </Document>,
        )
        expect(JSON.stringify(ir)).toBe(
            '{"v":1,"pages":[{"children":[{"t":"text","text":""}]}]}',
        )
    })
})

describe('async components', () => {
    test('run concurrently and keep document order', async () => {
        const started: string[] = []
        async function Slow({ label, ms }: { label: string; ms: number }) {
            started.push(label)
            return <Text>{await delay(label, ms)}</Text>
        }
        const ir = await renderToIr(
            <Document>
                <Page>
                    <Slow label="first" ms={20} />
                    <Text>middle</Text>
                    <Slow label="last" ms={1} />
                </Page>
            </Document>,
        )
        expect(started).toEqual(['first', 'last'])
        expect(ir.pages[0]?.children).toEqual([
            text('first'),
            text('middle'),
            text('last'),
        ])
    })

    test('may load data, render async children and pass promises', async () => {
        expect(await renderToIr(<Invoice />)).toEqual(
            document({ title: 'Invoice' }, [
                page({}, [
                    view({}, [text('Customer 7'), text('pending text')]),
                    text('from a promise'),
                ]),
            ]),
        )
    })

    test('renderToIrSync rejects async components at their JSX source', () => {
        const error = caught(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <Loader /> {/* marker: async-loader */}
                    </Page>
                </Document>,
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: expect.stringContaining(
                'renderSync() cannot render the async component <Loader>; use render() instead',
            ),
            source: { lineNumber: lineOf('marker: async-loader') },
        })
    })

    test('renderToIrSync rejects promise children', () => {
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>{delay(<Text>late</Text>)}</Page>
                </Document>,
            ),
        ).toThrow('renderSync() cannot wait for a promise child')
    })
})

describe('cancellation', () => {
    test('an aborted signal rejects before any component runs', async () => {
        const reason = new Error('the editor changed the draft')
        let calls = 0
        function Counted() {
            calls += 1
            return <Text>counted</Text>
        }
        const error = await rejected(
            renderToIr(
                <Document>
                    <Page>
                        <Counted />
                    </Page>
                </Document>,
                { signal: AbortSignal.abort(reason) },
            ),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'ABORTED', cause: reason })
        expect(calls).toBe(0)
    })

    test('an immediate abort rejects a synchronous tree', async () => {
        const controller = new AbortController()
        const reason = new Error('the editor changed the draft')
        const evaluating = renderToIr(<Invoice />, {
            signal: controller.signal,
        })
        controller.abort(reason)
        expect(await rejected(evaluating)).toMatchObject({
            code: 'ABORTED',
            cause: reason,
        })
    })

    test('stops the traversal and rejects at once while a component waits', async () => {
        const controller = new AbortController()
        const started: string[] = []
        let release: (() => void) | undefined
        function Never() {
            started.push('never')
            // Data that never arrives: only the signal ends the evaluation.
            return new Promise<PdfNode>(() => undefined)
        }
        async function Waits() {
            started.push('waits')
            await new Promise<void>((resolve) => {
                release = resolve
            })
            return <After />
        }
        function After() {
            started.push('after')
            return <Text>after</Text>
        }
        const evaluating = rejected(
            renderToIr(
                <Document>
                    <Page>
                        <Never />
                        <Waits />
                    </Page>
                </Document>,
                { signal: controller.signal },
            ),
        )
        await delay(undefined, 5)
        controller.abort()
        const error = await evaluating
        expect(error).toMatchObject({ code: 'ABORTED' })
        // The component that resumes after the abort renders no children.
        release?.()
        await delay(undefined, 5)
        expect(started).toEqual(['never', 'waits'])
    })

    test('keeps an ABORTED reason as it is, without a component stack', async () => {
        const reason = new RentnerPdfError('ABORTED', 'superseded')
        const controller = new AbortController()
        function Aborts() {
            controller.abort(reason)
            return <NeverEvaluated />
        }
        const error = await rejected(
            renderToIr(
                <Document>
                    <Page>
                        <Aborts />
                    </Page>
                </Document>,
                { signal: controller.signal },
            ),
        )
        expect(error).toBe(reason)
        expect(error).not.toHaveProperty('componentStack')
    })

    test('a signal that never aborts changes nothing', async () => {
        expect(
            await renderToIr(<Invoice />, {
                signal: new AbortController().signal,
            }),
        ).toEqual(await renderToIr(<Invoice />))
    })
})

describe('invalid trees', () => {
    test('text outside <Text> points at its container', () => {
        const error = caught(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <View className="marker-stray">stray</View>
                    </Page>
                </Document>,
            ),
        )
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: expect.stringMatching(
                /^Text must be inside <Text>: found "stray" in <View> \(at .+evaluate\.test\.tsx:\d+:\d+\)$/,
            ),
            source: {
                fileName: import.meta.path,
                lineNumber: lineOf('marker-stray'),
                columnNumber: 25,
            },
        })
    })

    test('a block inside <Text> is invalid', () => {
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <Text>
                            <View />
                        </Text>
                    </Page>
                </Document>,
            ),
        ).toThrow(
            '<Text> accepts strings, numbers, placeholders, notes and inline <Text> or <Link> elements. Found <View>.',
        )
    })

    test('an inline run rejects a block destination and locates the run', () => {
        const error = caught(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <Text>
                            <Text id="inline-destination">Text</Text>
                        </Text>
                    </Page>
                </Document>,
            ),
        )
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: expect.stringContaining(
                '<Text> does not accept `id` inside <Text>',
            ),
            source: {
                fileName: import.meta.path,
                lineNumber: lineOf('id="inline-destination"'),
            },
        })
    })

    test.each([
        [
            'a page inside a view',
            <Document>
                <Page>
                    <View>
                        <Page />
                    </View>
                </Page>
            </Document>,
            '<Page> must be a direct child of <Document>; found it inside <View>',
        ],
        [
            'a view directly inside the document',
            <Document>
                <View />
            </Document>,
            '<View> must be inside a <Page>; found it directly inside <Document>',
        ],
        [
            'a nested document',
            <Document>
                <Page>
                    <Document />
                </Page>
            </Document>,
            '<Document> must be the root element; found it inside <Page>',
        ],
        [
            'a page as the root',
            <Page />,
            'The root element must render one <Document>; found <Page>',
        ],
        [
            'an empty root',
            <></>,
            'The root element must render one <Document>; it rendered nothing',
        ],
        [
            'two documents',
            <>
                <Document />
                <Document />
            </>,
            'The root element must render one <Document>; found <Document>, <Document>',
        ],
    ])('rejects %s', (_, element, message) => {
        expect(() => renderToIrSync(element)).toThrow(message)
    })

    test('rejects objects and functions as children', () => {
        const object: unknown = { name: 'x' }
        const fn: unknown = Text
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>{object as PdfNode}</Page>
                </Document>,
            ),
        ).toThrow('as a child, found an object with keys {name}')
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>{fn as PdfNode}</Page>
                </Document>,
            ),
        ).toThrow('Functions are not valid children; render function Text')
    })
})

describe('component errors', () => {
    test('keep the thrown error and add a component stack', () => {
        const failure = new Error('no data')
        function Broken(): PdfNode {
            throw failure
        }
        const error = caught(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <View>
                            <Broken /> {/* marker: broken */}
                        </View>
                    </Page>
                </Document>,
            ),
        )
        expect(error).toBe(failure)
        const file = import.meta.path
        expect(failure).toHaveProperty(
            'componentStack',
            [
                `\n    in Broken (at ${file}:${lineOf('marker: broken')}:29)`,
                `\n    in View (at ${file}:${lineOf('marker: broken') - 1}:25)`,
                `\n    in Page (at ${file}:${lineOf('marker: broken') - 2}:21)`,
                `\n    in Document (at ${file}:${lineOf('marker: broken') - 3}:17)`,
            ].join(''),
        )
    })

    test('async errors carry the stack of the async component', async () => {
        const error = await rejected(
            renderToIr(
                <Document>
                    <Page>
                        <Section />
                    </Page>
                </Document>,
            ),
        )
        expect(error).toHaveProperty('message', 'lookup failed')
        const stack = (error as { componentStack: string }).componentStack
        expect(
            stack
                .split('\n')
                .filter((line) => line !== '')
                .map((line) => line.trim().split(' ')[1]),
        ).toEqual(['Fails', 'View', 'Section', 'Page', 'Document'])
    })

    test('a failing async sibling does not leave unhandled rejections', async () => {
        // The sync error wins; the later rejection must stay observed.
        const failure = await rejected(
            renderToIr(
                <Document>
                    <Page>
                        <Late />
                        <View>stray</View>
                    </Page>
                </Document>,
            ),
        )
        expect(failure).toMatchObject({ code: 'INVALID_DOCUMENT' })
        await Bun.sleep(20)
    })
})
