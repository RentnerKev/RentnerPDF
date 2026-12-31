import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    document,
    image,
    link,
    note,
    page,
    text,
    view,
    type Engine,
} from '../../index.ts'
import { elementAt, elementLabel } from '../../preview/elements.ts'
import { PREVIEW_VERSION } from '../../preview/request.ts'
import { fixture } from '../fixtures.ts'
import { bitmaps, canvas, installFakeCanvas } from './fake-canvas.ts'
import { pages, paint, remoteRender, start, textOf } from './live-session.ts'

let engine: Engine
let removeFakeCanvas: () => void
let remote: ReturnType<typeof remoteRender>
beforeAll(async () => {
    removeFakeCanvas = installFakeCanvas()
    engine = await createEngine()
    remote = remoteRender(engine)
})
afterAll(() => removeFakeCanvas())

test('the client draws the list version of the engine', () => {
    const source = readFileSync(
        new URL('../../../../core/src/preview.rs', import.meta.url),
        'utf8',
    )
    expect(source).toContain(`PREVIEW_VERSION: u16 = ${PREVIEW_VERSION};`)
})

describe('a live preview', () => {
    test('has the pages, text, links, outline and elements of the PDF', async () => {
        const { show } = start(remote)
        const live = await show(
            document({ title: 'All' }, [
                page({}, [
                    text({ id: 'title', bookmark: 'Invoice' }, 'Invoice'),
                    view({ id: 'lines' }, [
                        text({ id: 'first' }, 'First line'),
                        link({ href: 'https://example.com/' }, [text('Site')]),
                    ]),
                ]),
            ]),
        )
        expect(live.pageCount).toBe(1)
        const content = await live.getPageContent(0)
        expect(await textOf(live, 0)).toContain('Invoice First line Site')
        const [title] = content.text
        expect(title!.width).toBeGreaterThan(30)
        expect(title!.height).toBeGreaterThan(10)
        expect(content.links).toMatchObject([{ href: 'https://example.com/' }])
        expect(await live.getOutline()).toMatchObject([
            { title: 'Invoice', page: 0, children: [] },
        ])
        // The same page keeps its content object, so React keeps the layer.
        expect(await live.getPageContent(0)).toBe(content)
        const { elements } = live.page(0)!
        const first = elements.find(({ id }) => id === 'first')!
        expect(elementAt(elements, first.x + 1, first.y + 1)).toBe(first)
        expect(elementLabel(first, content, 'Element')).toBe('First line')
        expect(elementAt(elements, 1, 700)).toBeUndefined()
    })

    test('has the texts of notes at their icons', async () => {
        const { show } = start(remote)
        const live = await show(
            document({ title: 'Draft' }, [
                page({ size: { width: 200, height: 100 } }, [
                    note({ title: 'Kim' }, 'Page\r\nTwo'),
                    text(['Total', note('Check this')]),
                ]),
            ]),
        )
        const { comments } = await live.getPageContent(0)
        const size = { width: 12, height: 12 }
        expect(comments).toMatchObject([
            { text: 'Page\nTwo', x: 176, y: 12, ...size },
            { text: 'Check this', y: 0, ...size },
        ])
        expect(comments![1]!.x).toBeGreaterThan(20)
    })

    test('text and elements are where a transform puts them', async () => {
        const { show } = start(remote)
        const place = 'mt-[82pt] ml-[50pt] w-[200pt] h-[20pt] leading-[20pt]'
        const live = await show(
            document({ title: 'Stamp' }, [
                page({ size: 'A4' }, [
                    text({ id: 'below' }, 'Below'),
                    text(
                        { id: 'stamp', className: `${place} -rotate-45` },
                        'Draft of the quote',
                    ),
                    text('Last'),
                ]),
            ]),
        )
        const content = await live.getPageContent(0)
        expect(content.text.map((run) => run.text)).toEqual([
            'Below',
            'Draft of the quote',
            'Last',
        ])
        const run = content.text[1]!
        expect(run.angle).toBeCloseTo(-45, 3)
        // The start of the line, below the center of the box at (150, 110).
        expect(run.x).toBeGreaterThan(70)
        expect(run.x).toBeLessThan(85)
        expect(run.y).toBeGreaterThan(170)
        expect(run.y).toBeLessThan(185)

        const { elements } = live.page(0)!
        const stamp = elements.find(({ id }) => id === 'stamp')!
        expect(elementAt(elements, 150, 110)).toBe(stamp)
        expect(elementAt(elements, 90, 170)).toBe(stamp)
        // In the rectangle around the stamp, but beside it.
        for (const [x, y] of [
            [90, 50],
            [210, 170],
        ] as const) {
            expect(x).toBeGreaterThan(stamp.x)
            expect(x).toBeLessThan(stamp.x + stamp.width)
            expect(y).toBeGreaterThan(stamp.y)
            expect(y).toBeLessThan(stamp.y + stamp.height)
            expect(elementAt(elements, x, y)).toBeUndefined()
        }
        expect(elementLabel(stamp, content, 'Element')).toBe(
            'Draft of the quote',
        )
    })

    test('an element that continues reports the same id on every page', async () => {
        const { show } = start(remote)
        const dataset = { field: 'terms', lineId: '7' }
        const terms = document({ title: 'Terms' }, [
            page({ size: 'A4' }, [
                text({ id: 'terms', dataset }, 'All terms apply. '.repeat(600)),
                view({ dataset: { secret: 'shown nowhere' } }, [text('End')]),
            ]),
        ])
        const live = await show(terms)
        expect(live.pageCount).toBe(3)
        const parts = Array.from({ length: live.pageCount }, (_, index) =>
            live
                .page(index)!
                .elements.filter((element) => element.id === 'terms'),
        )
        for (const part of parts)
            expect(part).toMatchObject([{ id: 'terms', dataset }])
        // The attributes are for the preview only.
        const plain = document({ title: 'Terms' }, [
            page({ size: 'A4' }, [
                text({ id: 'terms' }, 'All terms apply. '.repeat(600)),
                view({}, [text('End')]),
            ]),
        ])
        expect(Buffer.from(await engine.render(terms))).toEqual(
            Buffer.from(await engine.render(plain)),
        )
    })

    test('an edit repaints only its lines and keeps other pages', async () => {
        const { show } = start(remote)
        const { signal } = new AbortController()
        const surfaces = [canvas(), canvas()] as const
        const before = await show(pages('One', 'Two'))
        await paint(before, surfaces[0], 0, signal)
        await paint(before, surfaces[1], 1, signal)
        expect(surfaces[0].width).toBe(596)
        for (const surface of surfaces)
            expect(surface.take()).toEqual(['drawCanvas'])
        const after = await show(pages('One more', 'Two'))
        await paint(after, surfaces[0], 0, signal)
        await paint(after, surfaces[1], 1, signal)
        expect(surfaces[0].take()).toEqual(['drawCanvas'])
        expect(surfaces[1].take()).toEqual([])
        expect(after.page(1)).toBe(before.page(1))
        expect(after.sizes).toBe(before.sizes)
        expect(await textOf(after, 0)).toBe('One more')
    })

    test('loads the pages it shows and reads the rest in groups', async () => {
        const lines = Array.from({ length: 90 }, (_, index) => `Page ${index}`)
        const requests: string[] = []
        const { show } = start((input, options) => {
            requests.push(options.request)
            return remote(input, options)
        })
        const live = await show(pages(...lines))
        expect(live.pageCount).toBe(90)
        expect(live.page(2)).toBeDefined()
        expect(live.page(3)).toBeUndefined()
        const { signal } = new AbortController()
        await Promise.all([
            paint(live, canvas(), 40, signal),
            paint(live, canvas(), 41, signal),
        ])
        expect(requests).toHaveLength(2)
        expect(live.page(39)).toBeDefined()
        expect(live.page(42)).toBeDefined()
        for (let index = 0; index < 90; index++) {
            // eslint-disable-next-line no-await-in-loop -- like the search
            const content = await live.getPageContent(index, {
                priority: 'background',
            })
            expect(content.text[0]!.text).toBe(`Page ${index}`)
        }
        expect(requests.length).toBeLessThanOrEqual(6)
        // The next revision asks for the visible pages, not the first ones.
        const next = await show(pages(...lines.slice(0, 41)))
        expect(next.page(40)).toBeDefined()
        expect(next.page(0)).toBeUndefined()
    })

    test('the newest input wins and stops what is older', async () => {
        const answers: (() => void)[] = []
        const signals: AbortSignal[] = []
        const { session, snapshots, show, next } = start(
            async (input, options) => {
                // Numbered by request: the engine may finish the
                // overlapping renders in any order.
                const request = signals.push(options.signal) - 1
                const answered =
                    request === 0
                        ? undefined
                        : new Promise<void>((resolve) => {
                              answers[request - 1] = resolve
                          })
                const bytes = await remote(input, options)
                await answered
                return bytes
            },
        )
        await show(pages('0'))
        for (const line of ['1', '2', '3', '4', '5'])
            session.update(pages(line))
        await Bun.sleep(50)
        // Three requests overlap; the rest waits as the newest input only.
        expect(answers).toHaveLength(3)
        const changed = next()
        answers[1]!()
        await changed
        expect(signals[1]!.aborted).toBeTrue()
        expect(snapshots).toHaveLength(2)
        await Bun.sleep(50)
        expect(answers).toHaveLength(4)
        const last = next()
        answers[3]!()
        await last
        const shown = snapshots.at(-1)
        if (shown?.kind !== 'pages') throw new Error('expected pages')
        expect(await textOf(shown.document, 0)).toBe('5')
        expect(signals[3]!.aborted).toBeTrue()
    })

    test('a local engine gets one preview at a time', async () => {
        let running = 0
        let most = 0
        const { session, show, next } = start(async (input, { request }) => {
            most = Math.max(most, ++running)
            await Bun.sleep(5)
            running--
            return engine.renderPreview(input, { request })
        })
        await show(pages('0'))
        const changed = next()
        for (const line of ['1', '2', '3']) session.update(pages(line))
        await changed
        await next()
        expect(most).toBe(1)
    })

    test('an older input that never finishes does not hold up the newest', async () => {
        const stuck = pages('stuck')
        const signals: AbortSignal[] = []
        const { session, show } = start((input, { request, signal }) => {
            signals.push(signal)
            return input === stuck
                ? new Promise(() => undefined)
                : engine.renderPreview(input, { request })
        })
        await show(pages('0'))
        session.update(stuck)
        session.update(pages('1'))
        await Bun.sleep(5)
        // The older one can still be done soon.
        expect(signals).toHaveLength(2)
        expect(await textOf(await show(pages('2')), 0)).toBe('2')
        expect(signals.map(({ aborted }) => aborted)).toEqual([
            false,
            true,
            false,
        ])
        expect(await textOf(await show(pages('3')), 0)).toBe('3')
    })

    test('a failed render keeps the last pages and reports the error', async () => {
        const failure = new Error('no such customer')
        let fails = false
        const { session, snapshots, errors, show, next } = start(
            (input, options) => {
                if (fails) throw failure
                return remote(input, options)
            },
        )
        await show(pages('Good'))
        fails = true
        const failed = next()
        session.update(pages('Bad'))
        await failed
        expect(errors.splice(0)).toEqual([failure])
        expect(snapshots).toHaveLength(1)
        fails = false
        expect(await textOf(await show(pages('Good again')), 0)).toBe(
            'Good again',
        )
    })

    test('an HTTP error is reported, a response body is read', async () => {
        let status = 500
        const { session, errors, show, next } = start(
            async (input, options) =>
                new Response(await remote(input, options), { status }),
        )
        const failed = next()
        session.update(pages('A'))
        await failed
        expect(String(errors.pop())).toContain('HTTP 500')
        status = 200
        expect(await textOf(await show(pages('B')), 0)).toBe('B')
    })

    test('exports the revision on the screen', async () => {
        const { session, show } = start(remote)
        const live = await show(pages('Shown'))
        session.update(pages('Newer'))
        const file = await live.getPdfBlob()
        expect(file.type).toBe('application/pdf')
        expect(Buffer.from(await file.arrayBuffer())).toEqual(
            Buffer.from(await engine.render(pages('Shown'))),
        )
    })
})

describe('the PDF fallback', () => {
    test('shows the PDF of a server without draw lists', async () => {
        const { session, snapshots, next } = start((input) =>
            engine.render(input),
        )
        const changed = next()
        session.update(pages('Only PDF'))
        await changed
        expect(snapshots).toMatchObject([{ kind: 'pdf' }])
        // Typing waits for a pause instead of rendering every key.
        const again = next()
        session.update(pages('Only PDF!'))
        session.update(pages('Only PDF!!'))
        await again
        expect(snapshots).toHaveLength(2)
    })

    test('asks for the PDF when the list has another version', async () => {
        const requests: string[] = []
        const { session, snapshots, next } = start(async (input, options) => {
            requests.push(options.request)
            const bytes = await remote(input, options)
            if (bytes[0] === 'R'.charCodeAt(0)) bytes[4] = PREVIEW_VERSION + 1
            return bytes
        })
        const changed = next()
        session.update(pages('Newer server'))
        await changed
        expect(snapshots).toMatchObject([{ kind: 'pdf' }])
        const again = next()
        session.update(pages('Newer server!'))
        await again
        expect(requests).toHaveLength(3)
        expect(requests[2]).toBe(requests[1])
    })
})

test('memory stays bounded over 500 updates with a changing image', async () => {
    const photo = fixture('images/photo.jpg')
    const { session, show } = start(remote)
    bitmaps.length = 0
    const { signal } = new AbortController()
    const surface = canvas()
    for (let count = 0; count < 500; count++) {
        // eslint-disable-next-line no-await-in-loop -- one edit after another
        const live = await show(
            document({ title: 'Edits' }, [
                page({}, [
                    image({ src: photo, alt: '' }),
                    ...Array.from({ length: 30 }, (_, row) =>
                        text(`${count} ${row} Text`),
                    ),
                ]),
            ]),
        )
        // eslint-disable-next-line no-await-in-loop -- one edit after another
        await paint(live, surface, 0, signal)
    }
    const { cache } = session
    expect(bitmaps).toHaveLength(1)
    expect(cache.faces.size).toBe(1)
    expect(cache.resources.size).toBe(1)
    expect(cache.pages.weight).toBeLessThanOrEqual(8 * 1024 * 1024)
}, 60_000)
