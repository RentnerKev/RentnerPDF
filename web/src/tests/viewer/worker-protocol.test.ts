// The messages of the viewer worker, answered by its source in this thread.
// worker.test.ts runs the bundled worker in a thread of its own.
import { afterAll, beforeAll, describe, expect, spyOn, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import { promises, readFileSync } from 'node:fs'
import { createEngine } from '../../index.ts'
import type {
    PdfPageKind,
    ViewerLayoutInput,
    ViewerRequest,
    ViewerResponse,
} from '../../viewer/Types/protocol.types.ts'
import type { PdfPageFrame } from '../../viewer/Types/viewer.types.ts'
import { fixture, notoSans } from '../fixtures.ts'
import { imageFile, jbig2Dots, maskFile, shownImages } from './image-file.ts'
import { pdfOf } from './range-server.ts'

interface Scope {
    addEventListener: unknown
    postMessage: unknown
    navigator: object
    ImageData: unknown
    OffscreenCanvas: unknown
}

type Message = Readonly<{ data: unknown; origin?: string; source?: unknown }>

const scope = globalThis as unknown as Scope
const original = {
    addEventListener: scope.addEventListener,
    postMessage: scope.postMessage,
    ImageData: scope.ImageData,
    OffscreenCanvas: scope.OffscreenCanvas,
}
const navigatorOf = Object.getOwnPropertyDescriptor(scope, 'navigator')

/** The `ImageData` of a browser, as far as the worker uses it. */
class PageImage {
    constructor(readonly data: Uint8ClampedArray) {}
}

/** The `OffscreenCanvas` of a browser, whose bitmap is a list of pixels. */
class PageCanvas {
    static isFull = false
    #pixels = new Uint8ClampedArray()

    constructor(
        public width: number,
        public height: number,
    ) {}

    getContext(type: string, options: object) {
        expect([type, options]).toEqual([
            '2d',
            { alpha: false, willReadFrequently: true },
        ])
        return {
            putImageData: ({ data }: PageImage) => {
                if (PageCanvas.isFull) throw new RangeError('Out of memory')
                this.#pixels = data.slice()
            },
        }
    }

    transferToImageBitmap() {
        return { pixels: this.#pixels, close() {} }
    }
}
let transferred: readonly object[] = []
let deliver: (message: Message) => void
let answered = Promise.withResolvers<ViewerResponse>()

// The client hands the compiled modules to the worker; without them the
// worker looks for the files next to its bundle.
function compiled(name: string): WebAssembly.Module {
    return new WebAssembly.Module(
        readFileSync(new URL(`../../wasm/pkg/${name}`, import.meta.url)),
    )
}
let pdfModule: WebAssembly.Module
let layoutModule: WebAssembly.Module

beforeAll(async () => {
    scope.addEventListener = (type: string, handle: typeof deliver) => {
        expect(type).toBe('message')
        deliver = handle
    }
    scope.postMessage = (
        reply: ViewerResponse,
        transfer: readonly object[],
    ) => {
        transferred = transfer
        answered.resolve(reply)
    }
    // The worker looks once for a browser that hands bitmaps over fast.
    scope.ImageData = PageImage
    scope.OffscreenCanvas = PageCanvas
    Object.defineProperty(scope, 'navigator', {
        configurable: true,
        value: { userAgentData: {} },
    })
    await import('../../viewer/worker.ts')
    scope.addEventListener = original.addEventListener
    if (navigatorOf) Object.defineProperty(scope, 'navigator', navigatorOf)
    pdfModule = compiled('rentnerpdf_viewer.wasm')
    layoutModule = compiled('rentnerpdf_viewer_layout.wasm')
})
afterAll(() => {
    Object.assign(scope, original)
})

async function send(data: ViewerRequest): Promise<ViewerResponse> {
    answered = Promise.withResolvers()
    deliver({ data })
    const reply = await answered.promise
    // A worker takes its next message in a later task.
    await Bun.sleep(0)
    return reply
}

function openFile(
    bytes: Uint8Array,
    options: Partial<Extract<ViewerRequest, { type: 'open' }>> = {},
) {
    return send({
        type: 'open',
        source: { pdf: new Blob([new Uint8Array(bytes)]) },
        cachedModule: pdfModule,
        returnModule: true,
        ...options,
    })
}

const form = new Blob([new Uint8Array(fixture('pdf/viewer-form.pdf'))])

function fill(values: Record<string, string>) {
    return send({ type: 'fill', pdf: form, values })
}

function failure(message: string, code?: string) {
    return {
        type: 'failed',
        error:
            code === undefined
                ? { message }
                : { rentnerpdf: { code, message } },
    }
}

const encoder = new TextEncoder()
function layout(
    changes: Partial<ViewerLayoutInput> = {},
    ...lines: string[]
): ViewerLayoutInput {
    return {
        ir: new Blob([
            encoder.encode(
                JSON.stringify({
                    v: 1,
                    pages: lines.map((text) => ({
                        size: { width: 200, height: 100 },
                        children: [{ t: 'text', text }],
                    })),
                }),
            ),
        ]),
        assets: [],
        fonts: [new Blob([new Uint8Array(notoSans)])],
        hasDefaultFonts: false,
        fontFallback: [],
        ...changes,
    }
}

function isOpaque(pixels: Uint8ClampedArray) {
    return pixels.every((value, index) => index % 4 !== 3 || value === 255)
}

function draw(scale: number, kind?: PdfPageKind) {
    return send({ type: 'render', index: 0, scale, kind })
}

function pixelsOf(reply: ViewerResponse): PdfPageFrame {
    if (reply.type !== 'rendered' || 'bitmap' in reply.frame)
        throw new Error('no pixels')
    return reply.frame
}

/** The lines of each page of the open document, from top to bottom. */
async function linesOf(pages: number): Promise<string[][]> {
    const lines: string[][] = []
    for (let index = 0; index < pages; index += 1) {
        // eslint-disable-next-line no-await-in-loop -- One message after another.
        const read = await send({ type: 'content', index })
        if (read.type !== 'content') throw new Error('no content')
        const byPlace = new Map<number, string>()
        for (const { text, y } of read.content.text) {
            const place = Math.round(y)
            byPlace.set(place, (byPlace.get(place) ?? '') + text)
        }
        lines.push(
            [...byPlace].toSorted(([a], [b]) => a - b).map(([, text]) => text),
        )
    }
    return lines
}

async function openLayout(changes: Partial<ViewerLayoutInput>) {
    return send({
        type: 'open',
        cachedModule: layoutModule,
        source: { layout: layout(changes, 'Text') },
    })
}

describe('viewer worker messages', () => {
    test('a request before a document is opened fails', async () => {
        for (const request of [
            { type: 'outline' },
            { type: 'content', index: 0 },
            { type: 'fill', pdf: form, values: {} },
            { type: 'export', source: { layout: layout({}, 'Text') } },
            { type: 'render', index: 0, scale: 1 },
        ] as const)
            // eslint-disable-next-line no-await-in-loop -- One message after another.
            expect(await send(request)).toMatchObject(
                failure('PDF viewer has no open document'),
            )
    })

    test('opens a PDF, then draws and reads its pages', async () => {
        const opened = await openFile(fixture('pdf/letterhead.pdf'))
        expect(opened).toMatchObject({
            type: 'opened',
            encrypted: false,
            // The owner already has the module.
            cachedModule: undefined,
        })
        if (opened.type !== 'opened') throw new Error('not opened')
        expect(opened.sizes[0]).toBeCloseTo(595.28, 1)
        expect(opened.sizes[1]).toBeCloseTo(841.89, 1)

        const drawn = await send({ type: 'render', index: 0, scale: 0.5 })
        const { width, height, rgba } = pixelsOf(drawn)
        expect([width, height]).toEqual([298, 421])
        expect(rgba).toHaveLength(width * height * 4)
        expect(isOpaque(rgba)).toBe(true)

        // Without paper, the empty areas of the page stay transparent.
        const transparent = await send({
            type: 'render',
            index: 0,
            scale: 0.5,
            kind: 'transparent',
        })
        expect(isOpaque(pixelsOf(transparent).rgba)).toBe(false)

        const read = await send({ type: 'content', index: 0 })
        if (read.type !== 'content') throw new Error('no content')
        expect(read.content.text.length).toBeGreaterThan(0)
        expect(await send({ type: 'outline' })).toEqual({
            type: 'outline',
            items: [],
        })
    })

    test('tells how a document wants to be opened', async () => {
        const initialView = {
            page: 2,
            zoom: 1.1,
            layout: 'spread-after-cover',
            scroll: false,
            sidebar: 'outline',
        } as const
        const page = { children: [{ t: 'text', text: 'Text' }] } as const
        const document = { v: 1, initialView, pages: [page, page] }
        // The view of a PDF and of a layout that has not become one.
        const engine = await createEngine({ fonts: [notoSans] })
        expect(await openFile(engine.renderSync(document))).toMatchObject({
            type: 'opened',
            initialView,
        })
        await engine.close()
        const ir = new Blob([JSON.stringify(document)])
        expect(await openLayout({ ir })).toMatchObject({
            type: 'opened',
            initialView,
        })

        const plain = await openFile(fixture('pdf/letterhead.pdf'))
        if (plain.type !== 'opened') throw new Error('not opened')
        expect(plain.initialView).toBeUndefined()
    })

    test('hands the pages of one size over as bitmaps', async () => {
        await openFile(fixture('pdf/letterhead.pdf'))
        const { rgba } = pixelsOf(await draw(0.5))

        // The first page of a size does not wait for a new canvas.
        const first = pixelsOf(await draw(0.5, 'bitmap'))
        expect(first.rgba).toEqual(rgba)
        expect(transferred).toEqual([first.rgba.buffer])
        const next = await draw(0.5, 'bitmap')
        expect(next).toEqual({
            type: 'rendered',
            frame: {
                width: 298,
                height: 421,
                bitmap: expect.objectContaining({ pixels: rgba }),
            },
        })
        if (next.type !== 'rendered' || !('bitmap' in next.frame))
            throw new Error('no bitmap')
        expect(transferred).toEqual([next.frame.bitmap])

        // Transparent pixels would lose precision, and callers of
        // `renderPage()` own theirs.
        expect(isOpaque(pixelsOf(await draw(0.5, 'transparent')).rgba)).toBe(
            false,
        )
        expect(pixelsOf(await draw(0.5)).rgba).toEqual(rgba)

        PageCanvas.isFull = true
        try {
            expect(pixelsOf(await draw(0.5, 'bitmap')).rgba).toEqual(rgba)
        } finally {
            PageCanvas.isFull = false
        }
        expect(pixelsOf(await draw(0.25, 'bitmap')).width).toBe(149)
        expect(await draw(0.25, 'bitmap')).toMatchObject({
            frame: { width: 149, height: 211, bitmap: {} },
        })
    })

    test('reports why a page or a file cannot be shown', async () => {
        await openFile(fixture('pdf/letterhead.pdf'))
        expect(await send({ type: 'render', index: 7, scale: 1 })).toEqual({
            type: 'failed',
            error: expect.objectContaining({
                name: 'RangeError',
                message: 'PDF page index is out of range',
            }),
        })
        expect(
            await send({ type: 'render', index: 0, scale: 0 }),
        ).toMatchObject(failure('PDF page scale must be positive and finite'))
        expect(
            await send({ type: 'render', index: 0, scale: 1000 }),
        ).toMatchObject(
            failure(
                'PDF viewer work or memory limit exceeded',
                'LIMIT_EXCEEDED',
            ),
        )
        expect(await openFile(encoder.encode('no PDF'))).toMatchObject(
            failure('Invalid PDF', 'INVALID_DOCUMENT'),
        )
    })

    test('asks for the missing bytes of a partly loaded file', async () => {
        expect(
            await openFile(encoder.encode('%PDF-1.7'), { partial: true }),
        ).toMatchObject({ type: 'missing' })
    })

    test('says that only the wish for a view needs a missing part', async () => {
        const part = pdfOf([
            [1, '<< /Type /Catalog /Pages 2 0 R /OpenAction 9 0 R >>'],
            [2, '<< /Type /Pages /Count 1 /Kids [3 0 R] >>'],
            [3, '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] >>'],
        ])
        expect(await openFile(part, { partial: true })).toMatchObject({
            type: 'missing',
            id: 9,
            isOptional: true,
        })
        const opened = await openFile(part, { partial: true, skipsView: true })
        expect(opened).toMatchObject({ type: 'opened' })
        expect('initialView' in opened && opened.initialView).toBeFalsy()
        // The complete file has no such object.
        expect(await openFile(part)).toMatchObject({ type: 'opened' })
    })

    test('lays out a document with the given fonts', async () => {
        const opened = await send({
            type: 'open',
            cachedModule: layoutModule,
            source: {
                layout: layout(
                    {
                        fontFallback: [
                            { script: 'Latn', families: ['Noto Sans'] },
                        ],
                    },
                    'First page',
                    'Second page',
                ),
            },
        })
        expect(opened).toMatchObject({
            type: 'opened',
            encrypted: false,
            sizes: Float64Array.of(200, 100, 200, 100),
        })
        const read = await send({ type: 'content', index: 1 })
        if (read.type !== 'content') throw new Error('no content')
        expect(read.content.text.map(({ text }) => text).join('')).toBe(
            'Second page',
        )
    })

    test('reports a layout that the engine rejects', async () => {
        expect(
            await openLayout({ fonts: [new Blob(['no font'])] }),
        ).toMatchObject({
            type: 'failed',
            error: { rentnerpdf: { code: 'UNSUPPORTED_FONT' } },
        })
        expect(await openLayout({ ir: new Blob(['{']) })).toMatchObject(
            failure(
                'Cannot lay out the document for preview',
                'INVALID_DOCUMENT',
            ),
        )
        expect(await openLayout({ fonts: [] })).toMatchObject({
            type: 'failed',
            error: { rentnerpdf: { code: 'FONT_NOT_FOUND' } },
        })
    })

    test('needs the module that fits the document', async () => {
        expect(
            await openFile(fixture('pdf/letterhead.pdf'), {
                cachedModule: layoutModule,
            }),
        ).toMatchObject(failure('Expected the PDF viewer module'))
        expect(
            await send({
                type: 'open',
                cachedModule: pdfModule,
                source: { layout: layout({}, 'Text') },
            }),
        ).toMatchObject(failure('Expected the layout viewer module'))
        expect(
            await openFile(fixture('pdf/letterhead.pdf'), {
                cachedModule: new WebAssembly.Module(
                    Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0),
                ),
            }),
        ).toMatchObject(
            failure('Incompatible RentnerPDF viewer WebAssembly interface'),
        )
    })

    test('only answers known requests of its owner', async () => {
        const replies: unknown[] = []
        const { postMessage } = scope
        scope.postMessage = (reply: unknown) => replies.push(reply)
        try {
            const data = { type: 'outline' }
            deliver({ data, origin: 'https://example.com' })
            deliver({ data, origin: 'null' })
            deliver({ data, source: {} })
            deliver({ data: { type: 'unknown' } })
            deliver({ data: 'outline' })
            deliver({ data: null })
            await Bun.sleep(0)
            expect(replies).toEqual([])
            deliver({ data, origin: '' })
            await Bun.sleep(0)
            expect(replies).toHaveLength(1)
        } finally {
            scope.postMessage = postMessage
        }
    })
})

function fileName(url: unknown) {
    return String(url).split('/').pop()!
}
/**
 * Opens a document without an engine from the page, which keeps the one the
 * worker compiles where it may compile WebAssembly itself.
 */
async function openOwn(
    source: ViewerRequest & { type: 'open' },
    returnModule = true,
) {
    return send({ ...source, cachedModule: undefined, returnModule })
}
function pdfFile(path: string): ViewerRequest & { type: 'open' } {
    return {
        type: 'open',
        source: { pdf: new Blob([new Uint8Array(fixture(path))]) },
    }
}

describe('the files next to the worker', () => {
    // The worker is bundled into `wasm/pkg`, so its source looks for the
    // engines and fonts in folders that do not have them.
    const { fetch } = globalThis
    const { readFile } = promises
    let isOffline = false
    let dictionaries = true
    const folder = new URL('../../', import.meta.url)
    function available(path: string) {
        if (isOffline) throw new Error(`offline: ${path}`)
        return new URL(path, folder)
    }
    const readFiles = spyOn(promises, 'readFile').mockImplementation((async (
        url: URL,
    ) => {
        const name = fileName(url)
        const isDictionary = name.endsWith('.bin')
        if (isDictionary && !dictionaries) throw new Error('Not found')
        const place = isDictionary ? 'wasm/pkg' : 'fonts'
        return readFile(available(`${place}/${name}`))
    }) as typeof readFile)
    beforeAll(() => {
        globalThis.fetch = (async (url: URL) =>
            fetch(available(`wasm/pkg/${fileName(url)}`))) as typeof fetch
    })
    afterAll(() => {
        globalThis.fetch = fetch
        readFiles.mockRestore()
    })

    const defaultLayout = {
        layout: layout({ fonts: [], hasDefaultFonts: true }, 'Text'),
    }
    async function offline(run: () => Promise<void>) {
        isOffline = true
        try {
            await run()
        } finally {
            isOffline = false
        }
    }

    test('are tried again after a failure', async () => {
        await offline(async () => {
            // Nobody waits for a preparation: it fails without a message.
            deliver({ data: { type: 'prepare' } })
            deliver({ data: { type: 'prepare', layout: true } })
            await Bun.sleep(0)
            expect(await openOwn(pdfFile('pdf/letterhead.pdf'))).toMatchObject(
                failure('offline: wasm/pkg/rentnerpdf_viewer.wasm'),
            )
            expect(
                await openOwn({ type: 'open', source: defaultLayout }),
            ).toMatchObject({ type: 'failed' })
        })
        // The page gets the engine for the next document.
        const opened = await openOwn(pdfFile('pdf/letterhead.pdf'))
        if (opened.type !== 'opened') throw new Error('not opened')
        expect(opened.cachedModule).toBeInstanceOf(WebAssembly.Module)
    })

    test('write form values into a copy of the PDF', async () => {
        await openFile(fixture('pdf/viewer-form.pdf'))
        const page = await send({ type: 'content', index: 0 })
        if (page.type !== 'content') throw new Error('no content')
        const field = page.content.fields?.find(
            ({ type, readOnly }) => type === 'text' && !readOnly,
        )
        if (field === undefined) throw new Error('no text field')
        const request: ViewerRequest = {
            type: 'fill',
            pdf: form,
            values: { [field.name]: 'Filled' },
        }
        await offline(async () => {
            expect(await send(request)).toMatchObject(
                failure('offline: wasm/pkg/rentnerpdf_viewer_writer.wasm'),
            )
        })
        // The page can have the module already.
        const writer = compiled('rentnerpdf_viewer_writer.wasm')
        await offline(async () => {
            expect(await send({ ...request, writer })).toMatchObject({
                type: 'exported',
            })
        })
        expect(await send({ ...request, writer: {} })).toMatchObject(
            failure('Invalid cached PDF viewer module'),
        )
        // Or it asks the worker to load it before there is something to save.
        deliver({ data: { type: 'prepare', writer: true } })
        await Bun.sleep(0)
        let filled: ViewerResponse | undefined
        await offline(async () => {
            filled = await send(request)
        })
        if (filled?.type !== 'exported') throw new Error('not exported')
        expect(filled.pdf.type).toBe('application/pdf')
        // The document on screen keeps its values.
        expect(await send({ type: 'content', index: 0 })).toEqual(page)

        await openFile(await filled.pdf.bytes())
        const reopened = await send({ type: 'content', index: 0 })
        if (reopened.type !== 'content') throw new Error('no content')
        expect(
            reopened.content.fields?.find(({ name }) => name === field.name),
        ).toMatchObject({ value: 'Filled' })
    })

    test('limit the size of form values', async () => {
        await openFile(fixture('pdf/viewer-form.pdf'))
        const limit = failure('PDF form edit limit exceeded', 'LIMIT_EXCEEDED')
        expect(await fill({ name: 'x'.repeat(65_537) })).toMatchObject(limit)
        const many = Object.fromEntries(
            Array.from({ length: 20 }, (_, index) => [
                `field ${index}`,
                'x'.repeat(60_000),
            ]),
        )
        expect(await fill(many)).toMatchObject(limit)
        expect(
            await fill({ name: 1 } as unknown as Record<string, string>),
        ).toMatchObject(failure('Expected a PDF form string'))
    })

    // Before the next test, which loads the decoders for good.
    test('leave no frame in memory when a mask cannot be decoded', async () => {
        // The exports of the reader that this test opens.
        const { Instance } = WebAssembly
        let reader: Record<string, () => number> = {}
        WebAssembly.Instance = class extends Instance {
            constructor(...options: ConstructorParameters<typeof Instance>) {
                super(...options)
                reader = this.exports as typeof reader
            }
        }
        try {
            await openFile(maskFile(), {
                cachedModule: compiled('rentnerpdf_viewer.wasm'),
            })
        } finally {
            WebAssembly.Instance = Instance
        }
        await offline(async () => {
            expect(
                await send({ type: 'render', index: 0, scale: 1 }),
            ).toMatchObject({
                type: 'failed',
                error: { rentnerpdf: { code: 'INCOMPLETE_RENDER' } },
            })
        })
        expect(reader.rpdf_viewer_frame_ptr?.()).toBe(0)
    })

    test('decrypt a PDF with its password', async () => {
        const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
        pdf.setProtection({ userPassword: 'geheim' })
        const locked = await pdf.save()
        await offline(async () => {
            expect(
                await openFile(locked, { password: 'geheim' }),
            ).toMatchObject(
                failure('offline: wasm/pkg/rentnerpdf_viewer_security.wasm'),
            )
        })
        expect(await openFile(locked)).toEqual({
            type: 'locked',
            cachedModule: undefined,
        })
        expect(await openFile(locked, { password: 'falsch' })).toMatchObject({
            type: 'locked',
        })
        expect(await openFile(locked, { password: 'geheim' })).toMatchObject({
            type: 'opened',
            encrypted: true,
        })
        expect(
            await send({ type: 'render', index: 0, scale: 1 }),
        ).toMatchObject({ type: 'rendered' })
        for (const password of ['x'.repeat(4097), 'ß'.repeat(4096)])
            expect(
                // eslint-disable-next-line no-await-in-loop -- one after another
                await openFile(locked, { password }),
            ).toMatchObject({ type: 'failed' })
        // A file without protection opens with any password.
        expect(
            await openFile(fixture('pdf/letterhead.pdf'), {
                password: 'geheim',
            }),
        ).toMatchObject({ type: 'opened', encrypted: false })
    })

    test('open a PDF that only has an owner password without one', async () => {
        const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
        pdf.setProtection({ ownerPassword: 'chefin' })
        const owned = await pdf.save()
        const opened = { type: 'opened', encrypted: true }
        const reply = await openFile(owned)
        expect(reply).toMatchObject(opened)
        expect(
            await send({ type: 'render', index: 0, scale: 1 }),
        ).toMatchObject({ type: 'rendered' })
        // The page keeps the module. A worker that takes over gets it and
        // learns that the file is encrypted.
        const { security } = reply as { security?: object }
        expect(security).toBeInstanceOf(WebAssembly.Module)
        expect(
            await openFile(owned, { isEncrypted: true, security }),
        ).toMatchObject(opened)
        expect(await openFile(owned, { password: 'chefin' })).toMatchObject(
            opened,
        )
        expect(await openFile(owned, { password: 'falsch' })).toMatchObject({
            type: 'locked',
        })
        // Only the complete file can be decrypted.
        expect(await openFile(owned, { partial: true })).toMatchObject({
            type: 'missing',
            id: 0,
        })
    })

    test('give the page the module that decrypted a PDF', async () => {
        const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
        pdf.setProtection({ userPassword: 'geheim' })
        const locked = await pdf.save()
        async function open(options: Parameters<typeof openFile>[1]) {
            const reply = await openFile(locked, {
                password: 'geheim',
                ...options,
            })
            if (reply.type !== 'opened') throw new Error('not opened')
            return reply
        }
        expect((await open({})).security).toBeInstanceOf(WebAssembly.Module)
        expect((await open({ returnModule: false })).security).toBeUndefined()

        const security = compiled('rentnerpdf_viewer_security.wasm')
        // The worker uses the module of the page and does not send it back,
        // whether or not it still has to find out that the file is encrypted.
        for (const isEncrypted of [false, true]) {
            // eslint-disable-next-line no-await-in-loop -- one after another
            const reply = await open({ security, isEncrypted })
            expect(reply.encrypted).toBe(true)
            expect(reply.security).toBeUndefined()
        }
        expect(
            await openFile(locked, { password: 'falsch', isEncrypted: true }),
        ).toMatchObject({ type: 'locked' })
        expect(
            await openFile(locked, { password: 'geheim', security: {} }),
        ).toMatchObject(failure('Invalid cached PDF viewer module'))
    })

    test('decode the JPEG 2000 and JBIG2 images of a page', async () => {
        await openFile(imageFile())
        const render = { type: 'render', index: 0, scale: 1 } as const
        await offline(async () => {
            // A scan must not look like an empty page.
            expect(await send(render)).toMatchObject({
                type: 'failed',
                error: {
                    rentnerpdf: {
                        code: 'INCOMPLETE_RENDER',
                        message: expect.stringMatching(
                            /^Cannot load \S+\/rentnerpdf_viewer_images\.wasm, .*offline/,
                        ),
                    },
                },
            })
        })
        const images = { gray: 128, dots: jbig2Dots }
        expect(shownImages(pixelsOf(await send(render)))).toEqual(images)
        await offline(async () => {
            expect(shownImages(pixelsOf(await send(render)))).toEqual(images)
        })
    })

    test('have the glyphs that a form lacks', async () => {
        await openOwn(pdfFile('pdf/viewer-form.pdf'))
        await offline(async () => {
            expect(await fill({ notes: 'Žluťoučký kůň' })).toMatchObject({
                type: 'failed',
            })
        })
        const filled = await fill({ notes: 'Žluťoučký kůň' })
        if (filled.type !== 'exported') throw new Error('not exported')
        await openOwn({ type: 'open', source: { pdf: filled.pdf } })
        const read = await send({ type: 'content', index: 0 })
        if (read.type !== 'content') throw new Error('no content')
        expect(read.content.fields).toMatchObject([
            { name: 'notes', value: 'Žluťoučký kůň' },
        ])
        expect(await fill({ notes: '漢字' })).toMatchObject({
            type: 'failed',
            error: {
                rentnerpdf: {
                    code: 'INCOMPLETE_RENDER',
                    message: expect.stringContaining(
                        'A PDF form character is unavailable',
                    ),
                },
            },
        })
    })

    test('have the dictionary for the text of a form', async () => {
        await openOwn(pdfFile('pdf/viewer-form.pdf'))
        const request: ViewerRequest = {
            type: 'fill',
            pdf: form,
            values: { notes: 'ภาษาไทยเป็นภาษาที่มีระดับเสียง' },
            fonts: [
                new Blob([
                    new Uint8Array(fixture('fonts/NotoSansThai-Regular.ttf')),
                ]),
            ],
        }
        dictionaries = false
        expect(await send(request)).toMatchObject({
            type: 'failed',
            error: {
                rentnerpdf: {
                    message: expect.stringContaining(
                        'rentnerpdf_dictionary_thai.bin',
                    ),
                },
            },
        })
        dictionaries = true
        expect(await send(request)).toMatchObject({ type: 'exported' })
    })

    test('set the text of a layout without fonts', async () => {
        deliver({ data: { type: 'prepare', layout: true } })
        expect(
            await openOwn({ type: 'open', source: defaultLayout }),
        ).toMatchObject({
            type: 'opened',
            sizes: Float64Array.of(200, 100),
        })
    })

    test('have the dictionary for the line breaks of a text', async () => {
        const thai =
            'ภาษาไทยเป็นภาษาที่มีระดับเสียงของคำแน่นอนและไม่มีการเว้นวรรคระหว่างคำในประโยค'.repeat(
                20,
            )
        const input = layout(
            {
                fonts: [
                    new Blob([
                        new Uint8Array(
                            fixture('fonts/NotoSansThai-Regular.ttf'),
                        ),
                    ]),
                ],
            },
            thai,
        )
        const source = { layout: input }
        const withoutDictionary = {
            type: 'failed',
            error: {
                rentnerpdf: {
                    code: 'INCOMPLETE_RENDER',
                    message: expect.stringContaining(
                        'rentnerpdf_dictionary_thai.bin, the dictionary for the line breaks of this text: offline: ',
                    ),
                },
            },
        }
        await openOwn({ type: 'open', source: { layout: layout({}, 'Text') } })
        await offline(async () => {
            expect(await openLayout(input)).toMatchObject(withoutDictionary)
        })
        const shown = await openOwn({ type: 'open', source })
        if (shown.type !== 'opened') throw new Error('not opened')
        const pages = shown.sizes.length / 2
        expect(pages).toBeGreaterThan(1)
        const lines = await linesOf(pages)
        expect(lines[0]!.length).toBeGreaterThan(1)

        // The writer breaks the lines at the same places.
        const written = await send({ type: 'export', source })
        if (written.type !== 'exported') throw new Error('not exported')
        const reopened = await openOwn({
            type: 'open',
            source: { pdf: written.pdf },
        })
        if (reopened.type !== 'opened') throw new Error('not opened')
        expect(reopened.sizes).toEqual(shown.sizes)
        expect(await linesOf(pages)).toEqual(lines)
    })

    test('write the PDF of a layout', async () => {
        const image = fixture('images/rgb.png')
        const input = layout(
            {
                ir: new Blob([
                    JSON.stringify({
                        v: 1,
                        pages: [
                            {
                                children: [
                                    { t: 'text', text: 'Export' },
                                    { t: 'image', asset: 0 },
                                ],
                            },
                        ],
                    }),
                ]),
                assets: [new Blob([new Uint8Array(image)])],
                fontFallback: [{ script: 'Latn', families: ['Noto Sans'] }],
            },
            'unused',
        )
        await openOwn({ type: 'open', source: { layout: input } })
        const reply = await send({
            type: 'export',
            source: { layout: input },
        })
        if (reply.type !== 'exported') throw new Error('not exported')
        expect(reply.pdf.type).toBe('application/pdf')
        const opened = await openOwn({
            type: 'open',
            source: { pdf: reply.pdf },
        })
        expect(opened).toMatchObject({ type: 'opened', encrypted: false })
        const read = await send({ type: 'content', index: 0 })
        if (read.type !== 'content') throw new Error('no content')
        expect(read.content.text.map(({ text }) => text)).toEqual(['Export'])
    })

    test('write the PDF of a layout apart from the open document', async () => {
        await openOwn(pdfFile('pdf/letterhead.pdf'))
        const before = await send({ type: 'content', index: 0 })
        const reply = await send({
            type: 'writeLayout',
            layout: layout({ fonts: [], hasDefaultFonts: true }, 'Rechnung'),
        })
        if (reply.type !== 'exported') throw new Error('not exported')
        expect(reply.pdf.type).toBe('application/pdf')
        // The open document stays as it was.
        expect(before.type).toBe('content')
        expect(await send({ type: 'content', index: 0 })).toEqual(before)

        await openOwn({ type: 'open', source: { pdf: reply.pdf } })
        const read = await send({ type: 'content', index: 0 })
        if (read.type !== 'content') throw new Error('no content')
        expect(read.content.text.map(({ text }) => text)).toEqual(['Rechnung'])
        expect(
            await send({
                type: 'writeLayout',
                layout: layout({ ir: new Blob(['{}']) }),
            }),
        ).toMatchObject({ type: 'failed' })
    })

    test('stay with a page that may not compile WebAssembly', async () => {
        // Firefox cannot pass a module to such a page: the reply would not
        // arrive (#392).
        for (const source of [
            pdfFile('pdf/letterhead.pdf'),
            { type: 'open', source: defaultLayout } as const,
        ]) {
            // eslint-disable-next-line no-await-in-loop -- One document after another.
            const opened = await openOwn(source, false)
            if (opened.type !== 'opened') throw new Error('not opened')
            expect(opened.cachedModule).toBeUndefined()
        }
        const pdf = await PDF.load(fixture('pdf/viewer-form.pdf'))
        pdf.setProtection({ userPassword: 'geheim' })
        const locked = new Blob([new Uint8Array(await pdf.save())])
        expect(
            await openOwn({ type: 'open', source: { pdf: locked } }, false),
        ).toEqual({ type: 'locked', cachedModule: undefined })
    })
})
