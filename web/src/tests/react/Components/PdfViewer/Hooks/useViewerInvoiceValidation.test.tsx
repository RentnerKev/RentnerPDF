/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import * as React from 'react'
import { readXmlInvoice } from '../../../../../invoice/read-xml-invoice.ts'
import {
    invoiceWasmEngine,
    readWithin,
} from '../../../../../invoice/wasm-invoice-reader.ts'
import type { InvoiceValidationState } from '../../../../../react/Components/InvoiceView/Types/invoice-validation.types.ts'
import type { ViewerInvoiceState } from '../../../../../react/Components/PdfViewer/Hooks/useViewerInvoice.ts'
import { useViewerInvoiceValidation } from '../../../../../react/Components/PdfViewer/Hooks/useViewerInvoiceValidation.ts'
import { invoiceReader } from '../../../../../viewer/internal-document.ts'
import type {
    ViewerInvoiceDocument,
    ViewerInvoiceReader,
} from '../../../../../viewer/Types/document.types.ts'
import { screenOf, withReactRoot } from '../../../client-root.ts'
import {
    invalidXml,
    minimumXml,
    validXml,
    warningXml,
} from '../../InvoiceView/invoice-validations.ts'

// React exposes act() in its development build.
const clientTest = test.skipIf(process.env.NODE_ENV === 'production')

const packagedWasm = new URL(
    '../../../../../wasm/pkg/rentnerpdf_invoice.wasm',
    import.meta.url,
)

/** A copy of the reader that no page compiles, as under a strict policy. */
function refusedWasm() {
    return new URL(`data:application/wasm;base64,AA==#${crypto.randomUUID()}`)
}

/** The reading of the tab with the file that it came from. */
async function readingOf(xml: string): Promise<ViewerInvoiceState> {
    const reading = await readXmlInvoice(xml)
    return { ...reading, file: { name: 'invoice.xml', xml: new Blob([xml]) } }
}

/** A document whose XML the page reads with the package's copy. */
function pageDocument(): ViewerInvoiceDocument {
    return {
        getInvoiceFile: async () => undefined,
        [invoiceReader]: {
            wasm: packagedWasm,
            read: () => Promise.reject(new Error('The page validates the XML')),
        },
    }
}

interface Probe {
    readonly document: ViewerInvoiceDocument
    readonly invoice: ViewerInvoiceState
    readonly pdfName?: string
}

/** Renders the hook and records every state it returns. */
async function withValidation(
    first: Probe,
    run: (tools: {
        readonly states: (InvoiceValidationState | undefined)[]
        readonly errors: unknown[]
        readonly latest: () => InvoiceValidationState | undefined
        readonly until: (condition: () => boolean) => Promise<void>
        readonly update: (next: Probe | undefined) => Promise<void>
    }) => Promise<void>,
): Promise<void> {
    const states: (InvoiceValidationState | undefined)[] = []
    const errors: unknown[] = []
    function onError(error: unknown) {
        errors.push(error)
    }
    function Validation({ document, invoice, pdfName }: Probe) {
        states.push(
            useViewerInvoiceValidation(document, invoice, onError, pdfName),
        )
        return null
    }
    await withReactRoot(async (root, container) => {
        function render(probe: Probe | undefined) {
            return React.act(async () =>
                root.render(probe ? <Validation {...probe} /> : null),
            )
        }
        await render(first)
        await run({
            states,
            errors,
            latest: () => states.at(-1),
            until: screenOf(container).until,
            update: render,
        })
    })
}

function isDone(state: InvoiceValidationState | undefined) {
    return state !== undefined && state.status !== 'validating'
}

for (const [name, xml, expected] of [
    ['valid', validXml, { status: 'valid', findings: [] }],
    [
        'valid with warnings',
        warningXml,
        {
            status: 'valid',
            rules: 'XRechnung 3.0.2',
            findings: [{ rule: 'BR-CL-21', severity: 'warning' }],
        },
    ],
    [
        'invalid',
        invalidXml,
        {
            status: 'invalid',
            findings: [
                { rule: 'UBL-SR-46', severity: 'error' },
                { rule: 'UBL-SR-47', severity: 'error' },
                { rule: 'BR-51', severity: 'warning', fields: ['BT-87'] },
                { rule: 'BR-CO-03', severity: 'error' },
            ],
        },
    ],
    [
        'not validatable',
        minimumXml,
        { status: 'not-validatable', profile: 'MINIMUM' },
    ],
] as const)
    clientTest(`validates an invoice that is ${name}`, async () => {
        const invoice = await readingOf(xml())
        await withValidation(
            { document: pageDocument(), invoice },
            async ({ states, errors, latest, until }) => {
                expect(states[0]).toEqual({ status: 'validating' })
                await until(() => isDone(latest()))
                const state = latest()
                if (state?.status !== 'ready')
                    throw new Error(JSON.stringify(state))
                expect(state.result).toMatchObject(expected)
                // The result is plain data, which a report saves as it is.
                expect(JSON.parse(JSON.stringify(state.result))).toEqual(
                    state.result,
                )
                expect(errors).toEqual([])
            },
        )
    })

clientTest('waits for an invoice that the tab shows', async () => {
    const document = pageDocument()
    const ready = await readingOf(validXml())
    await withValidation(
        { document, invoice: { status: 'loading' } },
        async ({ states, latest, until, update }) => {
            expect(states).toEqual([undefined])
            await update({ document, invoice: { status: 'absent' } })
            await update({
                document,
                invoice: { status: 'unsupported', file: ready.file },
            })
            expect(new Set(states)).toEqual(new Set([undefined]))
            await update({ document, invoice: ready })
            await until(() => latest()?.status === 'ready')
        },
    )
})

clientTest(
    'validates in the worker where the page cannot instantiate the reader',
    async () => {
        const engine = invoiceWasmEngine(packagedWasm)
        const asked: { validate?: boolean; signal?: AbortSignal }[] = []
        const reader: ViewerInvoiceReader = {
            wasm: refusedWasm(),
            read: async (xml, limits, options = {}) => {
                asked.push(options)
                const { read, validate } = await engine
                return readWithin(
                    options.validate ? validate : read,
                    xml,
                    limits,
                )
            },
        }
        const document = { ...pageDocument(), [invoiceReader]: reader }
        await withValidation(
            { document, invoice: await readingOf(invalidXml()) },
            async ({ errors, latest, until }) => {
                await until(() => isDone(latest()))
                expect(latest()).toMatchObject({
                    status: 'ready',
                    result: { status: 'invalid', rules: 'XRechnung 3.0.2' },
                })
                expect(asked).toHaveLength(1)
                expect(asked[0]?.validate).toBe(true)
                expect(asked[0]?.signal?.aborted).toBe(false)
                expect(errors).toEqual([])
            },
        )
    },
)

/**
 * A worker that replies only when the test lets it, even after the request
 * was given up.
 */
function pendingWorker() {
    const asked: { signal?: AbortSignal; reply: () => void }[] = []
    const reader: ViewerInvoiceReader = {
        wasm: refusedWasm(),
        read: (_xml, _limits, { signal } = {}) =>
            new Promise((resolve) => {
                asked.push({
                    signal,
                    reply: () =>
                        resolve(
                            JSON.stringify({
                                status: 'not-validatable',
                                syntax: 'cii',
                                profile: 'MINIMUM',
                                specificationId: 'urn:factur-x.eu:1p0:minimum',
                                message: 'Not EN 16931.',
                            }),
                        ),
                })
            }),
    }
    return { reader, asked }
}

clientTest(
    'stops a validation without an error for another document',
    async () => {
        const worker = pendingWorker()
        const document = {
            ...pageDocument(),
            [invoiceReader]: worker.reader,
        }
        const next = pageDocument()
        await withValidation(
            { document, invoice: await readingOf(minimumXml()) },
            async ({ errors, latest, until, update }) => {
                await until(() => worker.asked.length > 0)
                const [first] = worker.asked
                const invoice = await readingOf(validXml())
                await update({ document: next, invoice })
                expect(first?.signal?.aborted).toBe(true)
                await until(() => isDone(latest()))
                // A late reply of the first worker changes nothing.
                first?.reply()
                await React.act(async () => Bun.sleep(0))
                expect(latest()).toMatchObject({
                    status: 'ready',
                    result: { status: 'valid' },
                })
                expect(errors).toEqual([])
            },
        )
    },
)

clientTest(
    'stops a validation without an error when the tab closes',
    async () => {
        const worker = pendingWorker()
        const document = { ...pageDocument(), [invoiceReader]: worker.reader }
        await withValidation(
            { document, invoice: await readingOf(validXml()) },
            async ({ states, errors, until, update }) => {
                await until(() => worker.asked.length > 0)
                await update(undefined)
                expect(worker.asked[0]?.signal?.aborted).toBe(true)
                const count = states.length
                worker.asked[0]?.reply()
                await React.act(async () => Bun.sleep(0))
                expect(states).toHaveLength(count)
                expect(errors).toEqual([])
            },
        )
    },
)

clientTest('reports a validation that fails', async () => {
    const failure = new Error('The worker stopped')
    const document = {
        ...pageDocument(),
        [invoiceReader]: {
            wasm: refusedWasm(),
            read: () => Promise.reject(failure),
        },
    }
    await withValidation(
        { document, invoice: await readingOf(validXml()) },
        async ({ errors, latest, until }) => {
            await until(() => isDone(latest()))
            expect(latest()).toEqual({ status: 'failed' })
            expect(errors).toEqual([failure])
        },
    )
})

clientTest(
    'validates with the package reader where the viewer has none',
    async () => {
        const document: ViewerInvoiceDocument = {
            getInvoiceFile: async () => undefined,
        }
        await withValidation(
            { document, invoice: await readingOf(warningXml()) },
            async ({ errors, latest, until }) => {
                await until(() => isDone(latest()))
                expect(latest()).toMatchObject({
                    status: 'ready',
                    result: {
                        status: 'valid',
                        findings: [{ rule: 'BR-CL-21' }],
                    },
                })
                expect(errors).toEqual([])
            },
        )
    },
)

clientTest(
    'keeps the file and the PDF name for the report, without validating again',
    async () => {
        const document = pageDocument()
        const invoice = await readingOf(validXml())
        await withValidation(
            { document, invoice, pdfName: 'Rechnung 4711.pdf' },
            async ({ latest, until, update }) => {
                await until(() => isDone(latest()))
                const first = latest()
                expect(first).toMatchObject({
                    status: 'ready',
                    file: invoice.file,
                    pdfName: 'Rechnung 4711.pdf',
                })
                // Another name changes the report, not the result.
                await update({ document, invoice, pdfName: 'RE-4712.pdf' })
                const renamed = latest()
                expect(renamed).toMatchObject({ pdfName: 'RE-4712.pdf' })
                expect(renamed?.status === 'ready' && renamed.result).toBe(
                    first?.status === 'ready' && first.result,
                )
                // An XML source has no PDF.
                await update({ document, invoice })
                expect(latest()).toMatchObject({ pdfName: undefined })
            },
        )
    },
)
