// `createWorkerEngine()` without `worker`: the package starts its own, which
// loads the files that the page names. The script is the one of the package,
// in a real Bun Worker; what only browsers do has a stand-in.
import { afterAll, afterEach, describe, expect, test } from 'bun:test'
import { cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createEngine, createWorkerEngine } from '../../index.ts'
import type { WorkerEngine } from '../../index.ts'
import { Document, Page, Text } from '../../components/components.ts'
import { dictionaryFiles } from '../../wasm/dictionaries.ts'
import { fixture } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'
import { replaceWorker } from './fake-worker.ts'
import { recordingPort } from './fakes.ts'

const source = new URL('../../', import.meta.url)
const engines: WorkerEngine[] = []
const folders: string[] = []
let fake: ReturnType<typeof replaceWorker> | undefined

afterEach(() => {
    fake?.restore()
    fake = undefined
})
afterAll(async () => {
    await Promise.all(engines.map((engine) => engine.close()))
    for (const folder of folders)
        rmSync(folder, { recursive: true, force: true })
})

async function opened(
    ...options: Parameters<typeof createWorkerEngine>
): Promise<WorkerEngine> {
    const engine = await createWorkerEngine(...options)
    engines.push(engine)
    return engine
}

const invoice = (
    <Document title="Invoice 42" creationDate="2026-01-02T03:04:05Z">
        <Page size="A5" className="p-8">
            <Text className="text-xl font-bold">Invoice 42</Text>
        </Page>
    </Document>
)

const thaiFont = fixture('fonts/NotoSansThai-Regular.ttf')
const thai = (
    <Document creationDate="2026-01-02T03:04:05Z">
        <Page size="A6" className="p-4">
            <Text>
                {'ภาษาไทยเป็นภาษาที่มีระดับเสียงของคำแน่นอนและไม่มีการเว้นวรรคระหว่างคำในประโยค'.repeat(
                    20,
                )}
            </Text>
        </Page>
    </Document>
)

describe('the worker of the package', () => {
    test('renders the same bytes as the engine on the page', async () => {
        const [worker, page] = await Promise.all([
            opened(),
            createEngine({ backend: 'wasm' }),
        ])
        try {
            expect(worker.version).toBe(page.version)
            expect(
                same(await worker.render(invoice), await page.render(invoice)),
            ).toBe(true)
        } finally {
            await page.close()
        }
    })

    test('loads the dictionary of a text and breaks its lines alike', async () => {
        const [worker, page] = await Promise.all([
            opened({ fonts: [thaiFont] }),
            createEngine({ backend: 'wasm', fonts: [thaiFont] }),
        ])
        try {
            expect(
                same(await worker.render(thai), await page.render(thai)),
            ).toBe(true)
        } finally {
            await page.close()
        }
    })

    test('takes fonts, limits and the directory of the files', async () => {
        const engine = await opened({
            assetBaseUrl: source.href,
            defaultFont: false,
            fonts: [fixture('fonts/NotoSansHebrew-Regular.ttf')],
            limits: { maxPages: 1 },
        })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Text>שלום</Text>
                </Page>
            </Document>,
        )
        expect(result.pageCount).toBe(1)
        expect(result.warnings).toEqual([])
        expect(
            await settle(
                engine.render(
                    <Document>
                        <Page />
                        <Page />
                    </Document>,
                ),
            ),
        ).toMatchObject({ code: 'LIMIT_EXCEEDED' })
    })

    test('names the file that did not load', async () => {
        const folder = mkdtempSync(join(tmpdir(), 'rentnerpdf-worker-'))
        folders.push(folder)
        const base = pathToFileURL(`${folder}/`).href
        const engine = 'wasm/pkg/rentnerpdf_browser.wasm'
        for (const file of ['wasm/pkg/rentnerpdf_worker.js', engine, 'fonts'])
            cpSync(new URL(file, source), join(folder, file), {
                recursive: true,
            })
        for (const [what, file] of [
            ['the RentnerPDF WebAssembly engine', engine],
            ['a default font', 'fonts/NotoSans-Regular.ttf'],
            ['a default font', 'fonts/NotoSans-BoldItalic.ttf'],
        ] as const) {
            rmSync(join(folder, file))
            // eslint-disable-next-line no-await-in-loop -- One missing file at a time.
            const outcome = await settle(
                createWorkerEngine({ assetBaseUrl: base }),
            )
            expect(outcome).toMatchObject({
                name: 'RentnerPdfError',
                message: expect.stringContaining(
                    `Cannot load ${what} from ${base}${file}: `,
                ),
            })
            cpSync(new URL(file, source), join(folder, file))
        }
        // Only a document with such a text needs its dictionary.
        const working = await opened({ assetBaseUrl: base, fonts: [thaiFont] })
        expect(working.backend).toBe('wasm')
        await working.render(invoice)
        const dictionary = 'wasm/pkg/rentnerpdf_dictionary_thai.bin'
        expect(await settle(working.render(thai))).toMatchObject({
            code: 'INTERNAL',
            message: expect.stringContaining(
                `Cannot load a dictionary for line breaks from ${base}${dictionary}: `,
            ),
        })
        cpSync(new URL(dictionary, source), join(folder, dictionary))
        expect((await working.renderDetailed(thai)).warnings).toEqual([])
    })
})

describe('starting it', () => {
    test('sends the URLs of the files next to the package', async () => {
        fake = replaceWorker()
        const opening = createWorkerEngine()
        const [worker] = fake.started
        expect(worker).toMatchObject({
            url: new URL('wasm/pkg/rentnerpdf_worker.js', source).href,
            options: { type: 'module' },
        })
        expect(worker?.init().files).toEqual({
            module: new URL('wasm/pkg/rentnerpdf_browser.wasm', source).href,
            dictionaries: dictionaryFiles.map(
                (file) => new URL(`wasm/pkg/${file}`, source).href,
            ),
            fonts: ['Regular', 'Bold', 'Italic', 'BoldItalic'].map(
                (style) => new URL(`fonts/NotoSans-${style}.ttf`, source).href,
            ),
        })
        worker?.ready()
        await (await opening).close()
        expect(worker?.terminated).toBe(true)
    })

    test('gives the worker whole URLs where a bundler shortens them', async () => {
        // Turbopack makes `new URL(file, import.meta.url)` one whose `href`
        // is a path. The worker cannot resolve it without its own location.
        const href = Object.getOwnPropertyDescriptor(URL.prototype, 'href')!
        const scope = globalThis as { location?: unknown }
        fake = replaceWorker()
        scope.location = { href: 'https://app.example/editor' }
        Object.defineProperty(URL.prototype, 'href', {
            ...href,
            get(this: URL) {
                const url = href.get?.call(this) as string
                return this.protocol === 'file:'
                    ? `/_next/static/media/${url.split('/').at(-1)}`
                    : url
            },
        })
        try {
            void settle(createWorkerEngine())
        } finally {
            Object.defineProperty(URL.prototype, 'href', href)
            delete scope.location
        }
        const media = 'https://app.example/_next/static/media'
        expect(fake.started[0]?.init().files).toEqual({
            module: `${media}/rentnerpdf_browser.wasm`,
            dictionaries: dictionaryFiles.map((file) => `${media}/${file}`),
            fonts: ['Regular', 'Bold', 'Italic', 'BoldItalic'].map(
                (style) => `${media}/NotoSans-${style}.ttf`,
            ),
        })
    })

    test('takes everything from assetBaseUrl, with its query', async () => {
        fake = replaceWorker()
        const opening = createWorkerEngine({
            assetBaseUrl: 'https://app.example/pdf?v=1',
        })
        const [worker] = fake.started
        expect(worker?.url).toBe(
            'https://app.example/pdf/wasm/pkg/rentnerpdf_worker.js?v=1',
        )
        expect(worker?.init().files).toMatchObject({
            module: 'https://app.example/pdf/wasm/pkg/rentnerpdf_browser.wasm?v=1',
            dictionaries: expect.arrayContaining([
                'https://app.example/pdf/wasm/pkg/rentnerpdf_dictionary_lao.bin?v=1',
            ]),
            fonts: expect.arrayContaining([
                'https://app.example/pdf/fonts/NotoSans-Bold.ttf?v=1',
            ]),
        })
        worker?.ready()
        await (await opening).close()
    })

    test('leaves the worker of the application as it is', async () => {
        fake = replaceWorker()
        const own = recordingPort()
        const opening = createWorkerEngine({ worker: own })
        expect(fake.started).toEqual([])
        expect(own.posted[0]).toMatchObject({ type: 'init' })
        expect(own.posted[0]).not.toHaveProperty('init.files')
        // Its error without a message says nothing of the package's files.
        own.dispatch('error', { type: 'error' })
        expect(String(await settle(opening))).toContain(
            'the render worker failed',
        )
    })

    test('explains a script that did not load', async () => {
        fake = replaceWorker()
        const opening = createWorkerEngine()
        const [worker] = fake.started
        worker?.dispatch('error', { type: 'error' })
        const message = String(await settle(opening))
        for (const part of [
            `cannot load the render worker from ${worker?.url}`,
            "add rentnerPdf() from '@rentnerkev/pdf/vite'",
            'pass assetBaseUrl',
        ])
            expect(message).toContain(part)
        expect(worker?.terminated).toBe(true)
    })

    test('keeps the reason of a worker that fails later', async () => {
        fake = replaceWorker()
        const opening = createWorkerEngine()
        const [worker] = fake.started
        worker?.ready()
        const engine = await opening
        const render = settle(engine.render(invoice))
        worker?.dispatch('error', { type: 'error' })
        expect(String(await render)).toContain('the render worker failed')
        await engine.close()
    })

    test('needs valid options and a browser', async () => {
        fake = replaceWorker()
        expect(
            await settle(createWorkerEngine({ limits: { maxPages: -1 } })),
        ).toBeInstanceOf(RangeError)
        expect(fake.started).toEqual([])
        fake.restore()

        fake = replaceWorker(null)
        expect(String(await settle(createWorkerEngine()))).toContain(
            'On a server, use render() or createEngine()',
        )
    })
})
