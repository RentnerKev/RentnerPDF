import type { Browser } from 'playwright'
import { PNG } from 'pngjs'
import { createEngine, type Engine } from '../../dist/index.js'
import { editVersions } from './edit-bundles.ts'
import {
    editDocument,
    editDocuments,
    markColors,
    type EditDocument,
} from './edit-documents.ts'

// `files`: the PDF in an iframe, which is what the preview showed before it
// drew pages. The server route needs the engine of this process, so only the
// current version has it.
const editRoutes = editVersions.flatMap(({ name, isLive }) => {
    const routes = !isLive
        ? (['files'] as const)
        : name === 'current'
          ? (['server', 'worker'] as const)
          : (['worker'] as const)
    return routes.map((route) => ({ version: name, route }))
})
type EditRoute = (typeof editRoutes)[number]

export interface EditSample extends EditRoute {
    readonly round: number
    readonly id: EditDocument
    /** `open`: the first page of a new browser context. */
    readonly kind: 'open' | 'edit'
    readonly ms: number
}

/** A connection with 50 ms round trips and 10 Mbit/s. */
const roundTripMs = 50
const bytesPerMs = 1250

const rgbOf = (color: string): [number, number, number] => [
    parseInt(color.slice(1, 3), 16),
    parseInt(color.slice(3, 5), 16),
    parseInt(color.slice(5, 7), 16),
]
const marks = markColors.map(rgbOf)

/** Which of the two marks a compositor frame shows. */
function visibleMark(data: string): number | undefined {
    const image = PNG.sync.read(Buffer.from(data, 'base64'))
    const counts = [0, 0]
    for (let i = 0; i < image.data.length; i += 4)
        for (const [index, color] of marks.entries())
            if (
                color.every(
                    (value, channel) =>
                        Math.abs(image.data[i + channel]! - value) < 40,
                )
            )
                counts[index]!++
    const [first = 0, second = 0] = counts
    if (Math.max(first, second) < 60) return undefined
    return first > second ? 0 : 1
}

export async function previewResponse(
    engine: Engine,
    body: string,
): Promise<Uint8Array> {
    const { name, count, request } = JSON.parse(body) as {
        name: EditDocument
        count: number
        request: string
    }
    const preview = await engine.renderPreview(editDocument(name, count), {
        request,
    })
    await new Promise((ready) =>
        setTimeout(ready, roundTripMs + preview.byteLength / bytesPerMs),
    )
    return preview
}

async function measurePage(
    browser: Browser,
    origin: string,
    id: EditDocument,
    { version, route }: EditRoute,
    edits: number,
): Promise<number[]> {
    const context = await browser.newContext({
        viewport: { width: 900, height: 960 },
        deviceScaleFactor: 1,
    })
    try {
        const page = await context.newPage()
        const session = await context.newCDPSession(page)
        let expected = 0
        let visible = Promise.withResolvers<number>()
        page.on('pageerror', (error) => visible.reject(error))
        session.on('Page.screencastFrame', (frame) => {
            void session
                .send('Page.screencastFrameAck', { sessionId: frame.sessionId })
                .catch(() => {})
            const { timestamp } = frame.metadata
            if (timestamp && visibleMark(frame.data) === expected)
                visible.resolve(timestamp * 1000)
        })
        await page.goto(
            `${origin}/edit/?document=${id}&route=${route}&assets=/${version}/`,
        )
        await session.send('Page.startScreencast', {
            format: 'png',
            maxWidth: 450,
            maxHeight: 480,
            everyNthFrame: 1,
        })
        const elapsed = async (start: number): Promise<number> => {
            const timeout = setTimeout(
                () =>
                    visible.reject(
                        new Error(`No page: ${version}/${route}/${id}`),
                    ),
                20_000,
            )
            try {
                return Math.round(((await visible.promise) - start) * 10) / 10
            } finally {
                clearTimeout(timeout)
            }
        }
        const samples = [
            await elapsed(
                await page.evaluate((source) => {
                    const begin = performance.timeOrigin + performance.now()
                    const script = document.createElement('script')
                    script.type = 'module'
                    script.src = source
                    document.head.append(script)
                    return begin
                }, `/${version}/edit-page.js`),
            ),
        ]
        for (let count = 1; count <= edits; count++) {
            // A pause between two edits, so each is measured on its own.
            // oxlint-disable-next-line no-await-in-loop -- one edit at a time
            await page.waitForTimeout(150)
            expected = count % 2
            visible = Promise.withResolvers<number>()
            // oxlint-disable-next-line no-await-in-loop -- one edit at a time
            const start = await page.evaluate((value) => {
                const begin = performance.timeOrigin + performance.now()
                window.edit(value)
                return begin
            }, count)
            // oxlint-disable-next-line no-await-in-loop -- one edit at a time
            samples.push(await elapsed(start))
        }
        return samples
    } finally {
        await context.close()
    }
}

/** Rotates the routes, so a slow moment of the machine hits all of them. */
export async function measureEdits(
    browser: Browser,
    origin: string,
    rounds: number,
    edits: number,
): Promise<EditSample[]> {
    const samples: EditSample[] = []
    for (let round = 0; round < rounds; round++)
        for (const id of editDocuments)
            for (let i = 0; i < editRoutes.length; i++) {
                const route = editRoutes[(round + i) % editRoutes.length]!
                // oxlint-disable-next-line no-await-in-loop -- never two at once
                const times = await measurePage(
                    browser,
                    origin,
                    id,
                    route,
                    edits,
                )
                console.log(round, id, route.version, route.route, ...times)
                for (const [index, ms] of times.entries())
                    samples.push({
                        round,
                        id,
                        ...route,
                        kind: index === 0 ? 'open' : 'edit',
                        ms,
                    })
            }
    return samples
}

/** The nearest-rank percentiles of every version, route and document. */
export function summarizeEdits(samples: readonly EditSample[]) {
    const groups = Map.groupBy(
        samples,
        ({ version, route, id, kind }) => `${version} ${route} ${id} ${kind}`,
    )
    return Object.fromEntries(
        [...groups].map(([name, group]) => {
            const times = group.map(({ ms }) => ms).toSorted((a, b) => a - b)
            const rank = (share: number) =>
                times[Math.ceil(times.length * share) - 1]!
            return [name, { p50: rank(0.5), p95: rank(0.95) }]
        }),
    )
}

/** The engine of the preview route, with the fonts of the package. */
export const previewEngine = (): Promise<Engine> => createEngine()
