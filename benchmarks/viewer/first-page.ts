import type { Browser, BrowserContext } from 'playwright'
import { PNG } from 'pngjs'
import type { DocumentId } from './documents.ts'
import type { PageServer } from './server.ts'

export const firstPageMethod =
    'Elapsed milliseconds from inserting the viewer bundle or iframe to the first Chromium compositor frame containing both page markers at one CSS pixel per PDF point. Each trial uses a new browser context and a 900 by 960 viewport. A local HTTP server sends code with brotli and lets the browser keep it; it answers byte ranges of PDFs, which the browser does not keep. Every page is bundled with code splitting and names the scripts that it imports statically as modulepreload, as Vite does. The network visit adds 50 ms to every request and shares 10 Mbit/s between them. The preload visit has the same network and also names the engine of RentnerPDF or the worker of PDF.js in a preload link. The cached visit opens the same page a second time in its browser context over that network. Viewer order rotates after each round.'

/** How a page is opened. See `firstPageMethod`. */
export type Visit = 'local' | 'network' | 'preload' | 'cached'

const everyDocument = ['s2', 's3', 's12', 's3-pdfmake'] as const
export const visits: Readonly<Record<Visit, readonly DocumentId[]>> = {
    local: everyDocument,
    network: everyDocument,
    // The shortest and the longest PDF show what these change.
    preload: ['s2', 's12'],
    cached: ['s2', 's12'],
}

/** The page of a viewer. Without a script it is Chromium's own viewer. */
export interface ViewerPage {
    readonly script?: string
    /** The scripts that it imports statically. */
    readonly imports?: readonly string[]
    /** The engine or the worker, for the visit with preload hints. */
    readonly engine?: { readonly url: string; readonly as: 'fetch' | 'script' }
}

// Inspect the same pixels for all four implementations, including Chromium's
// built-in extension. Frame timestamps exclude time spent decoding the PNG.
function painted(data: string): boolean {
    const image = PNG.sync.read(Buffer.from(data, 'base64'))
    let top = 0,
        bottom = 0,
        first = -1,
        last = -1
    for (let i = 0; i < image.data.length; i += 4) {
        const r = image.data[i]!,
            g = image.data[i + 1]!,
            b = image.data[i + 2]!
        if (r > 225 && g < 30 && b > 155 && b < 220) {
            if (top++ === 0) first = i / 4
        }
        if (r < 30 && g > 225 && b > 35 && b < 95) {
            if (bottom++ === 0) last = i / 4
        }
    }
    // At one CSS pixel per PDF point, the two corners of this A4 page
    // are 547 by 794 pixels apart. Reject thumbnails and other zoom levels.
    const scale = 900 / image.width
    const dx = ((last % image.width) - (first % image.width)) * scale
    const dy =
        (Math.floor(last / image.width) - Math.floor(first / image.width)) *
        scale
    return (
        top >= 16 &&
        bottom >= 16 &&
        Math.abs(dx - 547) < 6 &&
        Math.abs(dy - 794) < 6
    )
}

/** Opens the document and returns the time until its first page is visible. */
async function open(
    context: BrowserContext,
    url: string,
    viewer: ViewerPage,
): Promise<number> {
    const page = await context.newPage()
    await page.goto(url)
    const session = await context.newCDPSession(page)
    const visible = Promise.withResolvers<number>()
    page.on('pageerror', (error) => visible.reject(error))
    page.on('response', (r) => {
        if (r.status() >= 400 && !r.url().endsWith('favicon.ico'))
            visible.reject(new Error(r.url() + ' HTTP ' + r.status()))
    })
    session.on('Page.screencastFrame', (frame) => {
        void session
            .send('Page.screencastFrameAck', { sessionId: frame.sessionId })
            .catch(() => {})
        if (frame.metadata.timestamp && painted(frame.data))
            visible.resolve(frame.metadata.timestamp * 1000)
    })
    await session.send('Page.startScreencast', {
        format: 'png',
        maxWidth: 450,
        maxHeight: 480,
        everyNthFrame: 1,
    })
    const start = await page.evaluate(({ script, imports = [], engine }) => {
        const begin = performance.timeOrigin + performance.now()
        function link(values: Partial<HTMLLinkElement>) {
            return document.head.append(
                Object.assign(document.createElement('link'), values),
            )
        }
        for (const href of imports) link({ rel: 'modulepreload', href })
        if (engine)
            link({
                rel: 'preload',
                as: engine.as,
                crossOrigin: 'anonymous',
                href: engine.url,
            })
        if (script) {
            const element = document.createElement('script')
            element.type = 'module'
            element.src = script
            document.head.append(element)
        } else {
            const frame = document.createElement('iframe')
            frame.src = 'document.pdf#toolbar=0&navpanes=0&zoom=75'
            document.getElementById('viewer')!.append(frame)
        }
        return begin
    }, viewer)
    const timeout = setTimeout(
        () => visible.reject(new Error(`No visible page at ${url}`)),
        15000,
    )
    try {
        const elapsed = (await visible.promise) - start
        if (!(elapsed > 0)) throw new Error('Invalid compositor timestamp')
        return Math.round(elapsed * 10) / 10
    } finally {
        clearTimeout(timeout)
    }
}

/** One sample of a viewer, in a browser context of its own. */
export async function sampleFirstPage(
    browser: Browser,
    server: PageServer,
    url: string,
    viewer: ViewerPage,
    visit: Visit,
): Promise<number> {
    const { engine, ...page } = viewer
    const context = await browser.newContext({
        viewport: { width: 900, height: 960 },
        deviceScaleFactor: 1,
    })
    try {
        if (visit === 'cached') {
            server.link = 'local'
            await open(context, url, page)
            // The rest of the first visit must not compete with the second.
            await context.pages()[0]!.waitForLoadState('networkidle')
            await context.pages()[0]!.close()
        }
        server.link = visit === 'local' ? 'local' : 'network'
        return await open(
            context,
            url,
            visit === 'preload' ? { ...page, engine } : page,
        )
    } finally {
        await context.close()
    }
}
