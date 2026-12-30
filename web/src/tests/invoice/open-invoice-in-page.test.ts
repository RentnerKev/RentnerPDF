// openInvoice() of the `browser` entry: the PDF engine runs in the worker of
// the page, and XML does without it.
import { afterAll, afterEach, beforeEach, expect, test } from 'bun:test'
import * as browser from '../../browser.ts'
import * as root from '../../index.ts'
import { fixture } from '../fixtures.ts'
import { settle } from '../settle.ts'
import { type ServedWorker, servedWorker } from '../worker/fakes.ts'

const { configurePdf, openInvoice } = browser
const xml = new TextDecoder().decode(fixture('zugferd/factur-x.xml'))
/** The fake engine finds the whole file as its XML, so this is both. */
const pdf = new TextEncoder().encode(
    xml.replace(/^<\?xml[^>]*\?>/, '<?note %PDF-1.7?>'),
)

const scope = globalThis as { Worker?: unknown }
const original = scope.Worker
let workers: ServedWorker[]
beforeEach(() => {
    workers = []
    scope.Worker = function FakeWorker() {
        const worker = servedWorker()
        workers.push(worker)
        return Object.assign(worker.port, { terminate: () => worker.close() })
    }
    // Another configuration, another worker.
    configurePdf({})
})
afterEach(() => {
    for (const worker of workers) worker.close()
    scope.Worker = original
})
afterAll(() => configurePdf({}))

test('the entry has everything of the root entry', () => {
    expect(Object.keys(browser)).toEqual(Object.keys(root))
    expect(openInvoice).not.toBe(root.openInvoice)
})

test('the engine starts with the first PDF', async () => {
    const received = await openInvoice(new File([xml], 'invoice.xml'))
    if (!received.invoice) throw new Error(received.message)
    expect(received.invoice.number).toBe('RE-2026-0042')
    expect((await received.validate()).valid).toBe(true)
    expect(workers).toHaveLength(0)

    const [first, second] = await Promise.all([
        openInvoice(new File([pdf], 'invoice.pdf')),
        openInvoice(pdf),
    ])
    expect(first).toMatchObject({
        invoice: { number: 'RE-2026-0042' },
        fileName: 'factur-x.xml',
    })
    expect(second.invoice).toEqual(first.invoice)
    expect(workers).toHaveLength(1)
    expect(await openInvoice(new File([], 'empty.pdf'))).toMatchObject({
        code: 'NO_INVOICE',
    })
})

test('a signal ends the wait for the engine, which starts for others', async () => {
    const options = Promise.withResolvers<browser.EngineOptions>()
    configurePdf(() => options.promise)
    const received = await openInvoice(xml)
    if (!received.invoice) throw new Error(received.message)
    const controller = new AbortController()
    const { signal } = controller
    const cancelled = [openInvoice(pdf, { signal }), received.toPdf({ signal })]
    const waiting = openInvoice(pdf)
    controller.abort()
    for (const call of cancelled)
        // eslint-disable-next-line no-await-in-loop -- one call after the other
        expect(await settle(call)).toMatchObject({ code: 'ABORTED' })
    options.resolve({})
    expect((await waiting).invoice?.number).toBe('RE-2026-0042')
    expect(workers).toHaveLength(1)
})

test('toPdf() renders in the worker, or with the engine that it gets', async () => {
    const received = await openInvoice(xml, { fileName: 'invoice.xml' })
    if (!received.invoice) throw new Error(received.message)
    const text = new TextDecoder().decode(
        await received.toPdf({ locale: 'de' }),
    )
    expect(text).toStartWith('%PDF-')
    expect(text).toContain('Rechnung RE-2026-0042')
    expect(workers).toHaveLength(1)

    const own = new Uint8Array([1])
    const engine = { render: async () => own as never }
    expect(await received.toPdf({ engine })).toBe(own as never)
    expect(workers[0]?.log.documents).toHaveLength(1)
})
