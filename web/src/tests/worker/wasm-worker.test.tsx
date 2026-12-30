// The worker engine with the real WebAssembly engine: served over a
// MessageChannel in this thread, and in a real Bun Worker, where a large
// render must leave this thread's event loop free.
import { afterAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    createWorkerEngine,
    RentnerPdfError,
    serveRenderWorker,
} from '../../index.ts'
import type {
    LimitsInput,
    PdfBytes,
    RenderProgress,
    WorkerEngine,
} from '../../index.ts'
import { Document, Image, Page, Text } from '../../components/components.ts'
import { PROGRESS_INTERVAL_MS } from '../../engine/progress.ts'
import { assetBudgetCases } from '../engine/asset-budgets.ts'
import { brokenDocument, longDocument } from '../engine/batch-documents.ts'
import { decrypted } from '../engine/decrypted.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

const engines: WorkerEngine[] = []

afterAll(() => {
    for (const engine of engines) void engine.close()
})

async function inChannel(limits?: LimitsInput): Promise<WorkerEngine> {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    const engine = await createWorkerEngine({
        worker: channel.port1,
        fonts: [notoSans],
        ...(limits === undefined ? {} : { limits }),
    })
    engines.push(engine)
    return engine
}

const invoice = (
    <Document title="Invoice 42">
        <Page size="A5" className="p-8">
            <Text className="text-xl font-bold">Invoice 42</Text>
            <Text className="pading-4">Thank you for your order.</Text>
            <Image src={fixture('images/rgb.png')} />
        </Page>
    </Document>
)

/** Renders with a font from the creation of the engine and a later one. */
async function renderWithFonts(
    first: string,
    later: string,
): Promise<PdfBytes> {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    const engine = await createWorkerEngine({
        worker: channel.port1,
        fonts: [fixture(first)],
    })
    engines.push(engine)
    await engine.registerFont(fixture(later))
    return engine.render(
        <Document creationDate="2026-01-02T03:04:05Z">
            <Page className="p-page">
                <Text>Open Sans שלום</Text>
            </Page>
        </Document>,
    )
}

describe('worker engine on WebAssembly', () => {
    for (const { name, input, limits, path } of assetBudgetCases) {
        test(`${name} limits reach the worker engine`, async () => {
            const limited = await inChannel(limits)
            const error = await limited
                .render(input)
                .catch((reason: unknown) => reason)
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({ code: 'LIMIT_EXCEEDED', path })

            const unlimited = await inChannel('unlimited')
            expect((await unlimited.render(input)).byteLength).toBeGreaterThan(
                0,
            )
        })
    }

    test('renders the same bytes as the WebAssembly engine on the page', async () => {
        const worker = await inChannel()
        const page = await createEngine({ backend: 'wasm', fonts: [notoSans] })
        const [fromWorker, onPage] = await Promise.all([
            worker.renderDetailed(invoice),
            page.renderDetailed(invoice),
        ])
        expect(Array.from(fromWorker.pdf)).toEqual(Array.from(onPage.pdf))
        expect(fromWorker.pageCount).toBe(onPage.pageCount)
        expect(fromWorker.warnings).toEqual(onPage.warnings)
        expect(fromWorker.imageDiagnostics).toEqual(onPage.imageDiagnostics)
        expect(fromWorker.imageDiagnostics).toHaveLength(1)
        expect(fromWorker.imageDiagnostics[0]?.source?.fileName).toContain(
            'wasm-worker.test.tsx',
        )
        expect(fromWorker.warnings[0]?.source?.fileName).toContain(
            'wasm-worker.test.tsx',
        )
    })

    test('takes web fonts at its creation and later', async () => {
        const plain = await renderWithFonts(
            'fonts/OpenSans-Variable-Subset.ttf',
            'fonts/NotoSansHebrew-Regular.ttf',
        )
        const packed = await renderWithFonts(
            'fonts/web/OpenSans-Variable-Subset.woff2',
            'fonts/web/NotoSansHebrew-Regular.woff2',
        )
        expect(pdfText(plain)).toContain('NotoSansHebrew')
        expect(same(packed, plain)).toBe(true)
    })

    test('renders a generated electronic invoice through the worker', async () => {
        const [sample] = eInvoiceSamples()
        if (sample === undefined)
            throw new Error('Expected an electronic invoice fixture')
        const worker = await inChannel()
        using page = await createEngine({ backend: 'wasm', fonts: [notoSans] })
        const [fromWorker, onPage] = await Promise.all([
            worker.render(sample.document),
            page.render(sample.document),
        ])
        expect(fromWorker).toEqual(onPage)
    })

    test('exports the same pages as the WebAssembly engine on the page', async () => {
        const worker = await inChannel()
        using page = await createEngine({ backend: 'wasm' })
        const source = fixture('pdf/viewer-form.pdf')
        const pages = [{ pageIndex: 0, rotate: 90 }] as const
        const [fromWorker, onPage] = await Promise.all([
            worker.exportPages(source, { pages }),
            page.exportPages(source, { pages }),
        ])
        expect(fromWorker).toEqual(onPage)
        const error = await worker
            .exportPages(source, { pages: [0, 7] })
            .catch((reason: unknown) => reason)
        expect(error).toMatchObject({
            code: 'INVALID_PAGE_SELECTION',
            path: 'pages[1]',
        })
    })

    test('merges the same files as the WebAssembly engine on the page', async () => {
        const worker = await inChannel()
        using page = await createEngine({ backend: 'wasm' })
        const form = fixture('pdf/viewer-form.pdf')
        const sources = [form, { pdf: fixture('pdf/letterhead.pdf') }, form]
        const [fromWorker, onPage] = await Promise.all([
            worker.mergePdfs(sources),
            page.mergePdfs(sources),
        ])
        expect(fromWorker).toEqual(onPage)
        const error = await worker
            .mergePdfs([form, fixture('images/rgb.png')])
            .catch((reason: unknown) => reason)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_PDF',
            path: 'sources[1]',
        })
    })

    test('protects renders, exports and merged files with a password', async () => {
        const worker = await inChannel()
        const encryption = { userPassword: 'öffnen' }
        const source = fixture('pdf/viewer-form.pdf')
        const files = await Promise.all([
            worker.render(invoice, { encryption }),
            worker.exportPages(source, { pages: [0], encryption }),
            worker.mergePdfs([source, source], { encryption }),
        ])
        for (const pdf of files) {
            expect(decrypted(pdf, '')).toBeUndefined()
            expect(decrypted(pdf, 'öffnen')).toBeDefined()
        }
    })

    test('reads the same invoice as the WebAssembly engine on the page', async () => {
        const [sample] = eInvoiceSamples()
        if (sample === undefined)
            throw new Error('Expected an electronic invoice fixture')
        const worker = await inChannel()
        using page = await createEngine({ backend: 'wasm', fonts: [notoSans] })
        const pdf = await page.render(sample.document)
        const [fromWorker, onPage] = await Promise.all([
            worker.getInvoiceFile(pdf),
            page.getInvoiceFile(pdf),
        ])
        expect(fromWorker?.name).toBe('factur-x.xml')
        expect(fromWorker).toEqual(onPage)
        expect(
            await worker.getInvoiceFile(fixture('pdf/viewer-form.pdf')),
        ).toBeUndefined()
        const error = await worker
            .getInvoiceFile(fixture('images/rgb.png'))
            .catch((reason: unknown) => reason)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'UNSUPPORTED_PDF' })
    })

    test('engine errors keep their code and path', async () => {
        const worker = await inChannel()
        const error = await worker
            .render(brokenDocument())
            .catch((reason: unknown) => reason)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_IMAGE',
            path: 'pages[0].children[0]',
        })
        // The engine in the worker still renders afterwards.
        expect((await worker.render(invoice)).byteLength).toBeGreaterThan(0)
    })

    test('a real worker renders while this thread stays responsive', async () => {
        const worker = new Worker(
            new URL('./render-worker.ts', import.meta.url),
        )
        const engine = await createWorkerEngine({ worker, fonts: [notoSans] })
        engines.push(engine)
        const small = await engine.render(invoice)
        expect(pdfText(small)).toStartWith('%PDF-')

        let ticks = 0
        const timer = setInterval(() => {
            ticks++
        }, 2)
        try {
            const updates: { progress: RenderProgress; at: number }[] = []
            const started = performance.now()
            const result = await engine.renderDetailed(longDocument(6000), {
                onProgress: (progress) =>
                    updates.push({ progress, at: performance.now() }),
            })
            const elapsed = performance.now() - started
            expect(result.pageCount).toBeGreaterThan(50)
            // On the page, the WebAssembly engine would block every tick.
            expect(ticks).toBeGreaterThan(Math.min(5, elapsed / 20))
            // The progress arrives while the worker renders, so a progress
            // bar on the page moves.
            expect(updates.at(-1)?.progress).toEqual({
                stage: 'done',
                page: result.pageCount,
                pages: result.pageCount,
                fraction: 1,
            })
            if (elapsed > 400) {
                const live = updates.filter(
                    ({ progress, at }) =>
                        progress.stage !== 'done' &&
                        at < started + elapsed - 50,
                )
                expect(live.length).toBeGreaterThan(0)
            }
        } finally {
            clearInterval(timer)
        }
    })

    test('posts the progress of a render served in a channel', async () => {
        const worker = await inChannel()
        const updates: RenderProgress[] = []
        const started = performance.now()
        const result = await worker.renderDetailed(invoice, {
            onProgress: (progress) => updates.push(progress),
        })
        const elapsed = performance.now() - started
        expect(updates.at(-1)).toEqual({
            stage: 'done',
            page: result.pageCount,
            pages: result.pageCount,
            fraction: 1,
        })
        // Within the first interval, nothing but the end.
        if (elapsed < PROGRESS_INTERVAL_MS) expect(updates).toHaveLength(1)
    })
})
