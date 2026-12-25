// Asynchronous outputs of the native engine validate the XML they wrote on
// its threads (#418): with the same errors as a synchronous output, once for
// outputs of one invoice at the same time, without a trace in their
// cancellation and progress, and without waiting for queued renders.
import { afterEach, beforeEach, describe, expect, spyOn, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    createInvoice,
    Document,
    type Engine,
    type Invoice,
    type InvoiceInput,
    type InvoiceProfile,
    invoiceToXml,
    Page,
    type RenderProgress,
    renderToIr,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import * as wasmReader from '../../invoice/wasm-invoice-reader.ts'
import type { XmlInvoiceReadLimits } from '../../invoice/Types/xml-invoice-reader.types.ts'
import { nativeBinding } from '../../native/loader.ts'
import * as React from '../../react.ts'
import { eventually } from '../engine/batch-documents.ts'
import { settle } from '../settle.ts'
import {
    expectBroken,
    input,
    invoiceDocument,
    line,
    thrown,
} from './generated-xml.tsx'

function validInvoice(number = input.number): Invoice {
    return createInvoice({ ...input, number })
}

/** An invoice that breaks BR-CL-14 and, further down, BR-CL-22. */
function brokenInvoice(changes: Partial<InvoiceInput> = {}): Invoice {
    return createInvoice({
        ...input,
        buyer: {
            ...input.buyer,
            address: { ...input.buyer.address, countryCode: 'ZZ' },
        },
        lines: [
            {
                ...line,
                tax: {
                    category: 'E',
                    rate: '0',
                    exemptionReasonCode: 'VATEX-EU-XYZ',
                },
            },
        ],
        ...changes,
    })
}

function reactDocument(invoice: Invoice, profile: InvoiceProfile) {
    return react(React.Document, {
        title: `Invoice ${invoice.number}`,
        lang: 'en',
        creationDate: '2026-12-01T09:30:00+01:00',
        eInvoice: { invoice, profile },
        children: react(React.Page, {}, react(React.Text, {}, 'Invoice')),
    })
}

/** The error's parts that a caller reads, without its stacks. */
function partsOf(error: unknown) {
    expect(error).toBeInstanceOf(RentnerPdfError)
    const { code, message, path, details } = error as RentnerPdfError
    return { code, message, path, details }
}

/** The error of a synchronous output of the same invoice. */
function synchronousError(invoice: Invoice): ReturnType<typeof partsOf> {
    return partsOf(thrown(() => invoiceToXml(invoice, { format: 'factur-x' })))
}

async function collect<T>(results: AsyncIterable<T>): Promise<T[]> {
    const collected: T[] = []
    for await (const result of results) collected.push(result)
    return collected
}

const { NativeEngine } = nativeBinding()
const limits = Object.values({
    maxInputBytes: Number.POSITIVE_INFINITY,
    maxDepth: 64,
    maxElements: Number.POSITIVE_INFINITY,
    maxAttributes: Number.POSITIVE_INFINITY,
} satisfies XmlInvoiceReadLimits) as [number, number, number, number]

let engine: Engine
/** Validations on the threads of an engine. */
let onThreads: ReturnType<
    typeof spyOn<typeof NativeEngine.prototype, 'validateXmlInvoice'>
>
/** Validations on the JavaScript thread, with any engine. */
let onThisThread: ReturnType<typeof spyOn<typeof wasmReader, 'readWithin'>>

beforeEach(async () => {
    engine = await createEngine({ backend: 'native', threads: 2 })
    onThreads = spyOn(NativeEngine.prototype, 'validateXmlInvoice')
    onThisThread = spyOn(wasmReader, 'readWithin')
})
afterEach(async () => {
    onThreads.mockRestore()
    onThisThread.mockRestore()
    await engine.close()
})

/** Every asynchronous output of an engine, to its end. */
const outputs: readonly (readonly [
    string,
    (invoice: Invoice, profile: InvoiceProfile) => Promise<unknown>,
])[] = [
    ['render()', (...of) => engine.render(invoiceDocument(...of))],
    [
        'renderDetailed()',
        (...of) => engine.renderDetailed(invoiceDocument(...of)),
    ],
    [
        'renderMany()',
        (...of) =>
            collect(
                engine.renderMany([invoiceDocument(...of)], {
                    stopOnError: true,
                }),
            ),
    ],
    [
        'renderToStream()',
        (...of) =>
            collect(
                engine.renderToStream(
                    invoiceDocument(...of),
                ) as AsyncIterable<Uint8Array>,
            ),
    ],
    [
        'renderPreview()',
        (...of) => engine.renderPreview(invoiceDocument(...of)),
    ],
    [
        'renderToPdf()',
        (...of) => React.renderToPdf(reactDocument(...of), { engine }),
    ],
    [
        'renderToPdfDetailed()',
        (...of) => React.renderToPdfDetailed(reactDocument(...of), { engine }),
    ],
]

/** The error and the stages of a render with progress. */
async function progressOf(invoice: Invoice) {
    const updates: RenderProgress[] = []
    const error = await settle(
        engine.render(invoiceDocument(invoice, 'EN 16931'), {
            onProgress: (update) => updates.push(update),
        }),
    )
    return { error, stages: updates.map(({ stage }) => stage) }
}

/** The errors of the validations handed to engine threads so far. */
function startedChecks(): Promise<unknown>[] {
    return onThreads.mock.results.map(({ value }) =>
        settle(value as Promise<string>),
    )
}

/** Keeps the only thread of an engine busy until the returned function runs. */
async function keepBusy(on: Engine): Promise<() => Promise<unknown>> {
    const document = await renderToIr(
        <Document title="Busy" lang="en">
            <Page>
                {Array.from({ length: 2_000 }, (_, index) => (
                    <Text>{`Paragraph ${index} of a long text`}</Text>
                ))}
            </Page>
        </Document>,
    )
    const { promise: started, resolve } = Promise.withResolvers<void>()
    const controller = new AbortController()
    // Seconds of work, of which the tests need a few milliseconds.
    const renders = Array.from({ length: 300 }, () =>
        settle(
            on.render(document, {
                signal: controller.signal,
                onProgress: () => resolve(),
            }),
        ),
    )
    await started
    return () => {
        controller.abort()
        return Promise.all(renders)
    }
}

describe('asynchronous outputs of the native engine', () => {
    test.each(outputs)('%s validates on an engine thread', async (_, run) => {
        expect(await run(validInvoice(), 'XRECHNUNG')).toBeTruthy()
        expect(onThreads).toHaveBeenCalledTimes(1)
        expect(onThisThread).not.toHaveBeenCalled()

        const invoice = brokenInvoice()
        const error = await settle(run(invoice, 'EN 16931'))
        expect(onThreads).toHaveBeenCalledTimes(2)
        expect(onThisThread).not.toHaveBeenCalled()
        expectBroken(error, 'BR-CL-14')
        // Exactly the error of a synchronous output, which checks another
        // invoice of the same content on this thread.
        expect(partsOf(error)).toEqual(synchronousError(brokenInvoice()))
        expect(onThisThread).toHaveBeenCalledTimes(1)
        // The next outputs, synchronous ones included, know the findings.
        expect(partsOf(await settle(run(invoice, 'EN 16931')))).toEqual(
            synchronousError(invoice),
        )
        expect(onThreads).toHaveBeenCalledTimes(2)
        expect(onThisThread).toHaveBeenCalledTimes(1)
    })

    test('both runtimes add their component stack to the error', async () => {
        const invoice = brokenInvoice()
        for (const run of [
            engine.render(invoiceDocument(invoice, 'EN 16931')),
            React.renderToPdf(reactDocument(invoice, 'EN 16931'), { engine }),
        ]) {
            // eslint-disable-next-line no-await-in-loop -- one error at a time
            const error = (await settle(run)) as RentnerPdfError
            expect(error.componentStack).toContain('Document')
        }
        expect(onThreads).toHaveBeenCalledTimes(1)
    })

    test('outputs of one invoice at the same time check it once', async () => {
        function all(invoice: Invoice, profile: InvoiceProfile) {
            return Promise.all(
                outputs.map(([, run]) => settle(run(invoice, profile))),
            )
        }
        const valid = validInvoice()
        expect(new Set(await all(valid, 'EN 16931'))).toEqual(
            new Set([undefined]),
        )
        expect(onThreads).toHaveBeenCalledTimes(1)
        // Another profile is other XML.
        await all(valid, 'XRECHNUNG')
        expect(onThreads).toHaveBeenCalledTimes(2)

        const errors = await all(brokenInvoice(), 'EN 16931')
        expect(onThreads).toHaveBeenCalledTimes(3)
        expect(onThisThread).not.toHaveBeenCalled()
        expect(errors).toHaveLength(outputs.length)
        // Each output has an error of its own with the same content.
        expect(new Set(errors).size).toBe(errors.length)
        for (const error of errors)
            expect(partsOf(error)).toEqual(partsOf(errors[0]))
    })

    test('no output waits for the check of another engine', async () => {
        const others = await Promise.all([
            createEngine({ backend: 'native', threads: 1 }),
            createEngine({ backend: 'wasm' }),
        ])
        const { promise, reject } = Promise.withResolvers<string>()
        onThreads.mockImplementationOnce(() => promise)
        const invoice = brokenInvoice()
        const document = invoiceDocument(invoice, 'EN 16931')
        const waiting = settle(engine.render(document))
        const errors = await Promise.all(
            [
                ...others.map((other) => other.render(document)),
                renderToIr(document),
            ].map(settle),
        )
        for (const error of errors) expectBroken(error, 'BR-CL-14')
        expect(onThreads).toHaveBeenCalledTimes(2)
        reject(new Error('no thread'))
        expect(await waiting).toMatchObject({ message: 'no thread' })
        await Promise.all(others.map((other) => other.close()))
    })

    test.each(['render()', 'renderToPdf()'])(
        '%s of an invoice waits in line once',
        async (output) => {
            const single = await createEngine({ backend: 'native', threads: 1 })
            const own = output === 'render()'
            const rendering = spyOn(
                NativeEngine.prototype,
                own ? 'render' : 'renderMarkup',
            )
            const stop = await keepBusy(single)
            const invoice = validInvoice()
            rendering.mockClear()
            const pdf = own
                ? single.render(invoiceDocument(invoice, 'EN 16931'))
                : React.renderToPdf(reactDocument(invoice, 'EN 16931'), {
                      engine: single,
                  })
            // It has passed its check and is in line while the only thread
            // still renders and hundreds of earlier renders wait.
            expect(
                await eventually(() => rendering.mock.calls.length > 0, 20_000),
            ).toBe(true)
            expect(onThreads).toHaveBeenCalledTimes(1)
            expect(single.stats().rendersQueued).toBeGreaterThan(100)
            await stop()
            expect((await pdf).byteLength).toBeGreaterThan(0)
            rendering.mockRestore()
            await single.close()
        },
    )

    test('parallel renders fail for the broken invoices alone', async () => {
        const documents = Array.from({ length: 60 }, (_, index) =>
            invoiceDocument(
                index % 7 === 3
                    ? brokenInvoice({ number: `INV-${index}` })
                    : validInvoice(`INV-${index}`),
                index % 2 === 0 ? 'EN 16931' : 'XRECHNUNG',
            ),
        )
        const results = await collect(
            engine.renderMany(documents, { concurrency: 8 }),
        )
        expect(results.map(({ index }) => index)).toEqual([...documents.keys()])
        for (const result of results) {
            if (result.index % 7 === 3) {
                expect(result).toMatchObject({ ok: false })
                expectBroken(result.ok ? undefined : result.error, 'BR-CL-14')
            } else expect(result).toMatchObject({ ok: true, pageCount: 1 })
        }
        expect(onThreads).toHaveBeenCalledTimes(documents.length)
        expect(onThisThread).not.toHaveBeenCalled()
    })

    test('a cancelled output leaves the check to the others', async () => {
        const invoice = brokenInvoice()
        const controller = new AbortController()
        const { signal } = controller
        const cancelled = [
            engine.render(invoiceDocument(invoice, 'EN 16931'), { signal }),
            React.renderToPdf(reactDocument(invoice, 'EN 16931'), {
                engine,
                signal,
            }),
        ].map(settle)
        const waiting = settle(
            engine.render(invoiceDocument(invoice, 'EN 16931')),
        )
        expect(onThreads).toHaveBeenCalledTimes(1)
        controller.abort()
        for (const error of await Promise.all(cancelled))
            expect(error).toMatchObject({ code: 'ABORTED' })
        expectBroken(await waiting, 'BR-CL-14')
        expect(onThreads).toHaveBeenCalledTimes(1)
    })

    test('the last output that aborts cancels the check', async () => {
        const invoice = validInvoice()
        const document = invoiceDocument(invoice, 'EN 16931')
        const first = new AbortController()
        const second = new AbortController()
        const cancelled = [first, second].map(({ signal }) =>
            settle(engine.render(document, { signal })),
        )
        expect(onThreads).toHaveBeenCalledTimes(1)
        const token = onThreads.mock.calls[0]?.[5]
        first.abort()
        expect(token?.cancelled).toBe(false)
        second.abort()
        expect(token?.cancelled).toBe(true)
        // An output from now on needs a check of its own.
        const next = engine.render(document)
        expect(onThreads).toHaveBeenCalledTimes(2)
        for (const error of await Promise.all(cancelled))
            expect(error).toMatchObject({ code: 'ABORTED' })
        expect((await next).byteLength).toBeGreaterThan(0)
        expect(onThreads).toHaveBeenCalledTimes(2)
    })

    test('closing the engine cancels its checks and waits for those that run', async () => {
        const waiting = Array.from({ length: 20 }, (_, index) =>
            settle(
                engine.render(
                    invoiceDocument(validInvoice(`INV-${index}`), 'EN 16931'),
                ),
            ),
        )
        const checks = startedChecks()
        expect(checks).toHaveLength(20)
        let running = checks.length
        for (const check of checks) void check.then(() => (running -= 1))
        await engine.close()
        expect(running).toBe(0)
        for (const [, , , , , cancel] of onThreads.mock.calls)
            expect(cancel?.cancelled).toBe(true)
        // Those that started before run to their end.
        for (const error of await Promise.all(checks))
            expect(String(error)).toMatch(/ABORTED|^undefined$/)
        for (const error of await Promise.all(waiting))
            expect(error).toMatchObject({ code: 'ABORTED' })
    })

    test('closing the engine cancels an output that waits', async () => {
        const other = await createEngine({ backend: 'native', threads: 1 })
        const invoice = validInvoice()
        const document = invoiceDocument(invoice, 'EN 16931')
        const cancelled = settle(engine.render(document))
        const waiting = other.render(document)
        expect(onThreads).toHaveBeenCalledTimes(2)
        const closed = engine.close()
        expect(await cancelled).toMatchObject({
            code: 'ABORTED',
            cause: { code: 'ENGINE_CLOSED' },
        })
        await closed
        // The output of the other engine has a check of its own.
        expect((await waiting).byteLength).toBeGreaterThan(0)
        expect(onThreads).toHaveBeenCalledTimes(2)
        await other.close()
    })

    test('reports progress only for a valid invoice', async () => {
        const broken = await progressOf(brokenInvoice())
        expectBroken(broken.error, 'BR-CL-14')
        expect(broken.stages).toEqual([])
        const valid = await progressOf(validInvoice())
        expect(valid.error).toBeUndefined()
        expect(valid.stages.at(-1)).toBe('done')
    })

    test('a check that could not run is tried again', async () => {
        const document = invoiceDocument(validInvoice(), 'EN 16931')
        onThreads.mockImplementationOnce(() =>
            Promise.reject(new Error('no thread')),
        )
        const failed = [engine.render(document), engine.render(document)]
        for (const error of await Promise.all(failed.map(settle)))
            expect(error).toMatchObject({ message: 'no thread' })
        expect((await engine.render(document)).byteLength).toBeGreaterThan(0)
        expect(onThreads).toHaveBeenCalledTimes(2)
    })
})

describe('outputs that stay on the JavaScript thread', () => {
    test('synchronous outputs check at once with the full rules', async () => {
        const document = invoiceDocument(brokenInvoice(), 'EN 16931')
        const errors = [
            thrown(() => engine.renderSync(document)),
            thrown(() => invoiceToXml(brokenInvoice(), { format: 'factur-x' })),
        ]
        expect(onThisThread).toHaveBeenCalledTimes(2)
        expect(onThreads).not.toHaveBeenCalled()
        for (const error of errors) expectBroken(error, 'BR-CL-14')
    })

    test('a synchronous output does not wait for a running check', async () => {
        const invoice = brokenInvoice()
        const document = invoiceDocument(invoice, 'EN 16931')
        const waiting = settle(engine.render(document))
        expectBroken(
            thrown(() => engine.renderSync(document)),
            'BR-CL-14',
        )
        expect(onThisThread).toHaveBeenCalledTimes(1)
        expectBroken(await waiting, 'BR-CL-14')
    })

    test('the WebAssembly engine has no threads', async () => {
        const wasm = await createEngine({ backend: 'wasm' })
        expectBroken(
            await settle(
                wasm.render(invoiceDocument(brokenInvoice(), 'EN 16931')),
            ),
            'BR-CL-14',
        )
        expect(onThisThread).toHaveBeenCalledTimes(1)
        expect(onThreads).not.toHaveBeenCalled()
        await wasm.close()
    })
})

function create() {
    return new NativeEngine([], [], { threads: 1 })
}

describe('NativeEngine.validateXmlInvoice()', () => {
    const { validateXmlInvoice } = nativeBinding()

    test('gives the JSON of the synchronous validation', async () => {
        const native = create()
        for (const xml of [
            invoiceToXml(validInvoice(), { format: 'factur-x' }),
            invoiceToXml(validInvoice(), { format: 'xrechnung-ubl' }),
            '<a/>',
            '<a>ä𝄞',
            '',
        ]) {
            const expected = validateXmlInvoice(xml, true, ...limits)
            // eslint-disable-next-line no-await-in-loop -- one XML at a time
            expect(await native.validateXmlInvoice(xml, ...limits)).toBe(
                expected,
            )
        }
        expect(
            JSON.parse(
                await native.validateXmlInvoice('<a/>', 3, 64, 100, 100),
            ),
        ).toMatchObject({ status: 'unreadable', reason: 'limit' })
        native.close()
    })

    test('does not start with a cancelled token', async () => {
        const native = create()
        const token = new (nativeBinding().NativeCancelToken)()
        token.cancel()
        const error = await settle(
            native.validateXmlInvoice('<a/>', ...limits, token),
        )
        expect(String(error)).toContain('ABORTED')
        native.close()
    })

    test('finishes what it started and refuses the rest after close()', async () => {
        const native = create()
        const running = Array.from({ length: 40 }, () =>
            native.validateXmlInvoice('<a/>', ...limits),
        )
        native.close()
        expect(new Set(await Promise.all(running)).size).toBe(1)
        expect(() => native.validateXmlInvoice('<a/>', ...limits)).toThrow(
            'ENGINE_CLOSED',
        )
    })

    test('rejects arguments of another type', () => {
        const native = create()
        const call = native.validateXmlInvoice.bind(native) as (
            ...args: unknown[]
        ) => unknown
        expect(() => call(new Uint8Array(1), ...limits)).toThrow()
        expect(() => call('<a/>', 'many')).toThrow()
        native.close()
    })
})
