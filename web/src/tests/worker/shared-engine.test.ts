// The engine that `usePdf()` and `<PdfPreview document>` share without
// `engine`: one worker for the page, and another one once that is of no use.
import { afterAll, afterEach, beforeEach, expect, test } from 'bun:test'
import { configurePdf, document, page } from '../../index.ts'
import { settle } from '../settle.ts'
import { replaceWorker } from './fake-worker.ts'

let fake: ReturnType<typeof replaceWorker>
beforeEach(() => {
    fake = replaceWorker()
})
afterEach(() => fake.restore())
afterAll(() => configurePdf({}))

let copies = 0
/** A page of its own: the module keeps the engine of the page. */
async function newPage() {
    return (await import(
        `../../worker/shared-engine.ts?copy=${++copies}`
    )) as typeof import('../../worker/shared-engine.ts')
}

test('all renders of a page share one engine', async () => {
    const { sharedWorkerEngine } = await newPage()
    expect(fake.started).toEqual([])
    const first = sharedWorkerEngine()
    const second = sharedWorkerEngine()
    expect(fake.started).toHaveLength(1)
    fake.started[0]?.ready()
    expect(await first).toBe(await second)
    expect(await sharedWorkerEngine()).toBe(await first)
    expect(fake.started).toHaveLength(1)
})

test('a failed start is tried again by the next render', async () => {
    const { sharedWorkerEngine } = await newPage()
    const failing = [sharedWorkerEngine(), sharedWorkerEngine()].map(settle)
    fake.started[0]?.dispatch('error', { type: 'error' })
    for (const outcome of await Promise.all(failing))
        expect(outcome).toBeInstanceOf(Error)
    expect(fake.started[0]?.terminated).toBe(true)

    const engine = sharedWorkerEngine()
    expect(fake.started).toHaveLength(2)
    fake.started[1]?.ready()
    expect((await engine).version).toBe('9.8.7-fake')
})

test('a worker that breaks is replaced', async () => {
    const { sharedWorkerEngine } = await newPage()
    const opening = sharedWorkerEngine()
    fake.started[0]?.ready()
    const broken = await opening
    fake.started[0]?.fail('out of memory')
    const next = sharedWorkerEngine()
    expect(fake.started).toHaveLength(2)
    fake.started[1]?.ready()
    expect(await next).not.toBe(broken)
    // The broken one is closed, and later errors of it change nothing.
    expect(fake.started[0]?.terminated).toBe(true)
    fake.started[0]?.fail('again')
    expect(await sharedWorkerEngine()).toBe(await next)
})

test('configurePdf() sets up the worker, which starts at once', async () => {
    const { sharedWorkerEngine } = await newPage()
    // The options of the server that a worker does not have change nothing.
    configurePdf({ strict: true, backend: 'native', threads: 2 })
    expect(fake.started).toEqual([])
    const opening = sharedWorkerEngine()
    expect(fake.started).toHaveLength(1)
    expect(fake.started[0]?.init()).toMatchObject({
        settings: { strict: true },
        defaultFont: true,
    })
    fake.started[0]?.ready()
    expect((await opening).backend).toBe('wasm')
})

test('the options of `browser` win, and the fonts of the server stay there', async () => {
    const { sharedWorkerEngine } = await newPage()
    configurePdf({
        fonts: ['fonts/Brand.ttf'],
        rootFontSize: 12,
        strict: true,
        browser: { fonts: [new Uint8Array([1, 2])], strict: false },
    })
    const opening = sharedWorkerEngine()
    const init = fake.started[0]?.init()
    expect(init?.settings).toMatchObject({
        strict: false,
        theme: { rootFontSize: 12 },
    })
    expect(init?.settings.fonts).toEqual([new Uint8Array([1, 2])])
    fake.started[0]?.ready()
    await opening
})

test('a page needs fonts of its own next to a path of the server', async () => {
    const { sharedWorkerEngine } = await newPage()
    const bytes = new Uint8Array([1])
    for (const [font, index] of [
        ['fonts/Brand.ttf', 0],
        ['C:\\fonts\\Brand.ttf', 1],
        [new URL('file:///app/fonts/Brand.ttf'), 1],
    ] as const) {
        const fonts = index === 0 ? [font, bytes] : [bytes, font]
        configurePdf({ fonts, browser: { strict: true } })
        // eslint-disable-next-line no-await-in-loop -- one configuration after the other
        expect(String(await settle(sharedWorkerEngine()))).toBe(
            `TypeError: fonts[${index}] of configurePdf() is a file for the server, which a page cannot read (${String(font)}). Name the fonts of the page, too: configurePdf({ fonts, browser: { fonts: ['/fonts/Brand.woff2'] } })`,
        )
    }
    expect(fake.started).toEqual([])
    // Without any, the page has the default font.
    configurePdf({ fonts: ['fonts/Brand.ttf'], browser: { fonts: [] } })
    const opening = sharedWorkerEngine()
    expect(fake.started[0]?.init().settings.fonts).toEqual([])
    fake.started[0]?.ready()
    await opening
})

test('a function loads the options with the first render', async () => {
    const { sharedWorkerEngine } = await newPage()
    let calls = 0
    configurePdf(async () => {
        calls += 1
        if (calls === 1) throw new Error('the font is not there')
        return { defaultFont: false }
    })
    expect(calls).toBe(0)
    expect(String(await settle(sharedWorkerEngine()))).toBe(
        'Error: the font is not there',
    )
    expect(fake.started).toEqual([])

    const opening = sharedWorkerEngine()
    await Bun.sleep(0)
    expect(fake.started).toHaveLength(1)
    expect(fake.started[0]?.init().defaultFont).toBe(false)
    fake.started[0]?.ready()
    expect(await sharedWorkerEngine()).toBe(await opening)
    expect(calls).toBe(2)
})

test('other options start another worker for the next render', async () => {
    const { sharedWorkerEngine } = await newPage()
    configurePdf({ strict: true })
    const opening = sharedWorkerEngine()
    fake.started[0]?.ready()
    const first = await opening
    configurePdf({ strict: false })
    expect(fake.started).toHaveLength(1)
    const next = sharedWorkerEngine()
    expect(fake.started[1]?.init().settings.strict).toBe(false)
    fake.started[1]?.ready()
    expect(await next).not.toBe(first)
    expect(fake.started[0]?.terminated).toBe(true)
    expect(fake.started[1]?.terminated).toBe(false)
    expect(await sharedWorkerEngine()).toBe(await next)
})

test('the same options, set again, start another worker too', async () => {
    const { sharedWorkerEngine } = await newPage()
    const options = { strict: true }
    configurePdf(options)
    void sharedWorkerEngine()
    configurePdf(options)
    void sharedWorkerEngine()
    expect(fake.started).toHaveLength(2)
})

test('renders finish on the engine that they started with', async () => {
    const { withSharedEngine } = await newPage()
    function render() {
        return withSharedEngine((engine) =>
            engine.renderDetailed(document({}, [page({})])),
        )
    }
    configurePdf({ strict: true })
    // The first render runs, the second one still waits for the engine.
    const running = render()
    fake.started[0]?.ready()
    await Bun.sleep(0)
    configurePdf({ strict: false })
    const next = render()
    configurePdf({ strict: true })
    const last = render()
    expect(fake.started).toHaveLength(3)

    fake.started[0]?.rendered(new Uint8Array([1]))
    expect([...(await running).pdf]).toEqual([1])
    expect(fake.started[1]?.terminated).toBe(false)
    fake.started[1]?.ready()
    await Bun.sleep(0)
    fake.started[1]?.rendered(new Uint8Array([2]))
    expect([...(await next).pdf]).toEqual([2])
    fake.started[2]?.ready()
    await Bun.sleep(0)
    fake.started[2]?.rendered(new Uint8Array([3]))
    expect([...(await last).pdf]).toEqual([3])
    // Those with other options stop after their last render.
    expect(fake.started.map(({ terminated }) => terminated)).toEqual([
        true,
        true,
        false,
    ])
})

test('a warning that throws stops the worker', async () => {
    const { sharedWorkerEngine } = await newPage()
    configurePdf({
        onWarning: ({ message }) => {
            throw new Error(message)
        },
    })
    const opening = sharedWorkerEngine()
    fake.started[0]?.ready([
        { code: 'INVALID_THEME', message: 'no such color', path: 'theme' },
    ])
    expect(String(await settle(opening))).toBe('Error: no such color')
    expect(fake.started[0]?.terminated).toBe(true)
})
