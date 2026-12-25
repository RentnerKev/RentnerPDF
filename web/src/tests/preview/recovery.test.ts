// What a session does when a server fails, and how letterheads get sharper.
import { afterAll, beforeAll, describe, expect, mock, test } from 'bun:test'
import { createEngine, document, page, text, type Engine } from '../../index.ts'
import { PreviewCache } from '../../preview/cache.ts'
import { PreviewSession } from '../../preview/session.ts'
import type {
    Picture,
    PreviewPage,
} from '../../preview/Types/draw-list.types.ts'
import { fixture } from '../fixtures.ts'
import { canvas, installFakeCanvas } from './fake-canvas.ts'
import { pages, paint, remoteRender, start } from './live-session.ts'

let engine: Engine
let remote: ReturnType<typeof remoteRender>
let removeFakeCanvas: () => void
beforeAll(async () => {
    removeFakeCanvas = installFakeCanvas()
    engine = await createEngine()
    remote = remoteRender(engine)
})
afterAll(() => {
    removeFakeCanvas()
    return engine.close()
})

describe('a failing server', () => {
    test('gets one request from a search through many pages', async () => {
        const failure = new Error('too many requests')
        let requests = 0
        const { show } = start((input, options) => {
            if (++requests > 1) throw failure
            return remote(input, options)
        })
        const lines = Array.from({ length: 300 }, (_, index) => `${index}`)
        const live = await show(pages(...lines))
        let failed = 0
        for (let index = 0; index < live.pageCount; index++)
            try {
                // eslint-disable-next-line no-await-in-loop -- like the search
                await live.getPageContent(index, { priority: 'background' })
            } catch (error) {
                expect(error).toBe(failure)
                failed++
            }
        expect(failed).toBe(297)
        expect(requests).toBe(2)
        // A page that comes into view still asks for itself.
        await expect(live.getPageContent(50)).rejects.toBe(failure)
        expect(requests).toBe(3)
    })

    test('is asked less often after several failures in a row', async () => {
        let requests = 0
        let isFailing = true
        const { session, errors, snapshots, next } = start((input, options) => {
            requests++
            if (isFailing) throw new Error('down')
            return remote(input, options)
        })
        for (const line of ['1', '2', '3']) {
            const failed = next()
            session.update(pages(line))
            // eslint-disable-next-line no-await-in-loop -- one after another
            await failed
        }
        expect(errors).toHaveLength(3)
        isFailing = false
        const recovered = next()
        session.update(pages('4'))
        session.update(pages('5'))
        await Bun.sleep(50)
        expect(requests).toBe(3)
        await recovered
        expect(requests).toBe(4)
        expect(snapshots).toHaveLength(1)
        // From here on, every change renders at once again.
        session.update(pages('6'))
        expect(requests).toBe(5)
    })
})

test('a preview without data renders once', async () => {
    let requests = 0
    const shown = Promise.withResolvers<void>()
    const session = new PreviewSession<undefined>({
        render: (_, options) => {
            requests++
            return remote(pages('No data'), options)
        },
        onChange: () => shown.resolve(),
        onError: shown.reject,
    })
    session.connect()
    session.update(undefined)
    session.update(undefined)
    await shown.promise
    expect(requests).toBe(1)
})

test('a page is only kept together with its images', () => {
    const cache = new PreviewCache()
    const content = Array.from({ length: 40 }, (_, index) => {
        const hash = `image ${index}`
        const resource = {
            kind: 'picture',
            bitmap: { width: 1600, height: 1200, close: () => undefined },
            scale: Infinity,
        } as unknown as Picture
        const entry = {
            hash: `page ${index}`,
            bytes: 100,
            resources: new Map([[hash, resource]]),
        } as unknown as PreviewPage
        return { hash, resource, entry }
    })
    // One answer brings all of its images before its pages.
    for (const { hash, resource } of content)
        cache.addResource(hash, resource, 1000)
    for (const { entry } of content) cache.addPage(entry)
    const kept = cache.pages.latest(cache.pages.size)
    expect(kept.length).toBe(cache.resources.size)
    expect(kept.length).toBeLessThan(content.length)
    for (const [, { resources }] of kept)
        for (const hash of resources.keys())
            expect(cache.resources.get(hash)).toBeDefined()
})

test('every letterhead gets as sharp as its canvas, with one request each', async () => {
    const scales: number[] = []
    const { show } = start((input, options) => {
        const bytes = Uint8Array.fromBase64(options.request, {
            alphabet: 'base64url',
        })
        scales.push(new DataView(bytes.buffer).getFloat32(3, true))
        return remote(input, options)
    })
    const src = fixture('pdf/letterhead.pdf')
    const live = await show(
        document(
            { title: 'Letters' },
            Array.from({ length: 5 }, (_, index) =>
                page({ letterhead: { src } }, [text(`Letter ${index}`)]),
            ),
        ),
    )
    expect(scales).toEqual([2])
    const { signal } = new AbortController()
    const first = new AbortController()
    /** Paints a page and waits until its sharp letterhead replaced it. */
    async function sharpen(index: number, shown: AbortSignal) {
        const surface = canvas()
        await paint(live, surface, index, shown, 4)
        surface.take()
        // eslint-disable-next-line no-await-in-loop -- Waits for one repaint.
        while (surface.drawn.length === 0) await Bun.sleep(5)
    }
    await sharpen(0, first.signal)
    expect(scales).toEqual([2, 4])
    first.abort()
    // The third page came with the first answer and is still coarse.
    await sharpen(2, signal)
    expect(scales).toEqual([2, 4, 4])
    await Bun.sleep(50)
    expect(scales).toHaveLength(3)
})

/** Takes the pixels of a page on their way from the viewer to a bitmap. */
const pixels = mock((_: Uint8ClampedArray, width: number, height: number) => ({
    width,
    height,
}))
function letter(src: Uint8Array) {
    return document({ title: 'Letter' }, [
        page({ letterhead: { src } }, [text('Letter')]),
    ])
}

describe('a letterhead from an engine that cannot draw it', () => {
    let wasm: Engine
    beforeAll(async () => {
        wasm = await createEngine({ backend: 'wasm' })
        Object.assign(globalThis, { ImageData: pixels })
    })
    afterAll(() => {
        Reflect.deleteProperty(globalThis, 'ImageData')
        return wasm.close()
    })

    test('is drawn by the viewer, again with more pixels after a zoom', async () => {
        const { show, errors } = start(remoteRender(wasm))
        pixels.mockClear()
        function widths() {
            return pixels.mock.calls.map(([, width]) => width)
        }
        const live = await show(letter(fixture('pdf/letterhead.pdf')))
        // Two pixels per point before anything is on the screen.
        expect(widths()).toEqual([1191])
        const { signal } = new AbortController()
        const surface = canvas()
        await paint(live, surface, 0, signal)
        expect(surface.take()).toEqual(['drawCanvas'])
        await paint(live, surface, 0, signal, 3)
        surface.take()
        // eslint-disable-next-line no-await-in-loop -- Waits for one repaint.
        while (surface.drawn.length === 0) await Bun.sleep(5)
        expect(widths()).toEqual([1191, 1786])
        expect(errors).toEqual([])
    })

    test('makes the preview show the PDF where the viewer cannot load', async () => {
        const { session, snapshots, next } = start(remoteRender(wasm))
        const { Worker } = globalThis
        globalThis.Worker = mock(() => {
            throw new Error('blocked by the policy of the page')
        }) as unknown as typeof Worker
        try {
            const changed = next()
            session.update(letter(fixture('pdf/letterhead.pdf')))
            await changed
        } finally {
            globalThis.Worker = Worker
        }
        expect(snapshots).toMatchObject([{ kind: 'pdf' }])
    })
})
