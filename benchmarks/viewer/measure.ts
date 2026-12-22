import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { cpus } from 'node:os'
import { resolve } from 'node:path'
import { text } from 'node:stream/consumers'
import { chromium, type Browser } from 'playwright'
import { PNG } from 'pngjs'
import { editBundle, otherBundle, versions, viewerBundle } from './bundles.ts'
import {
    measureEdits,
    previewEngine,
    previewResponse,
    summarizeEdits,
} from './edit.ts'
import manifest from './package.json' with { type: 'json' }
import { linkNames, PageServer } from './server.ts'

const root = resolve(import.meta.dirname, '../..')
const output = resolve(root, 'benchmarks/results/viewer')
const documents = ['s2', 's3', 's12'] as const
type DocumentId = (typeof documents)[number]
/** The script that shows the document, or none for Chromium's own viewer. */
const scripts = {
    rentner: '/current/viewer/rentner.js',
    // The release to compare with, if it is built.
    ...(versions.some(({ name }) => name === 'baseline') && {
        baseline: '/baseline/viewer/rentner.js',
    }),
    iframe: undefined,
    'react-pdf': '/react-pdf/react-pdf.js',
    pdfjs: '/pdfjs/pdfjs.js',
}
type Viewer = keyof typeof scripts
const viewers = Object.keys(scripts) as Viewer[]

const engine = await previewEngine()
const server = new PageServer((path, request, response) => {
    if (path === '/preview') {
        void (async () => {
            try {
                response.end(await previewResponse(engine, await text(request)))
            } catch (error) {
                console.error(error)
                response.writeHead(500).end()
            }
        })()
        return true
    }
    if (path !== '/edit/' && !documents.some((id) => path === `/${id}/`))
        return false
    response.writeHead(200, { 'Content-Type': 'text/html' })
    response.end(
        '<!doctype html><style>*{margin:0;border:0}html,body,#viewer,iframe{width:100%;height:100%}#viewer>section{height:100%!important;max-height:none!important}</style><div id="viewer"></div>',
    )
    return true
})
for (const name of ['react-pdf', 'pdfjs'] as const)
    server.addFolder(`/${name}/`, otherBundle(name))
for (const id of documents)
    server.add(`/${id}/document.pdf`, resolve(output, id + '.pdf'))
server.add(
    '/pdf.worker.min.mjs',
    resolve(
        import.meta.dirname,
        'node_modules/pdfjs-dist/build/pdf.worker.min.mjs',
    ),
)
for (const version of versions) {
    const base = `/${version.name}/`
    server.addFolder(base, editBundle(version))
    server.addFolder(`${base}viewer/`, viewerBundle(version))
    server.addFolder(`${base}wasm/pkg/`, version.wasm)
    server.addFolder(`${base}fonts/`, resolve(version.dist, 'fonts'))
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

async function sample(
    browser: Browser,
    origin: string,
    viewer: Viewer,
    id: DocumentId,
) {
    const context = await browser.newContext({
        viewport: { width: 900, height: 960 },
        deviceScaleFactor: 1,
    })
    try {
        const page = await context.newPage()
        await page.goto(origin + '/' + id + '/')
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
        const start = await page.evaluate((source) => {
            const begin = performance.timeOrigin + performance.now()
            if (source) {
                const script = document.createElement('script')
                script.type = 'module'
                script.src = source
                document.head.append(script)
            } else {
                const frame = document.createElement('iframe')
                frame.src = 'document.pdf#toolbar=0&navpanes=0&zoom=75'
                document.getElementById('viewer')!.append(frame)
            }
            return begin
        }, scripts[viewer])
        const timeout = setTimeout(
            () =>
                visible.reject(
                    new Error('No visible page for ' + viewer + '/' + id),
                ),
            15000,
        )
        try {
            const elapsed = (await visible.promise) - start
            if (!(elapsed > 0)) throw new Error('Invalid compositor timestamp')
            return Math.round(elapsed * 10) / 10
        } finally {
            clearTimeout(timeout)
        }
    } finally {
        await context.close()
    }
}

const origin = await server.listen()
const browser = await chromium.launch({ channel: 'chromium', headless: true })
try {
    const samples = []
    const repeats = process.argv.includes('--quick') ? 1 : 12
    for (const link of linkNames) {
        server.link = link
        for (let round = 0; round < repeats; round++) {
            for (const id of documents) {
                for (let i = 0; i < viewers.length; i++) {
                    const viewer = viewers[(round + i) % viewers.length]!
                    // eslint-disable-next-line no-await-in-loop -- never benchmark two viewers at once
                    const ms = await sample(browser, origin, viewer, id)
                    console.log(link, round, id, viewer, ms)
                    samples.push({ link, round, id, viewer, ms })
                }
            }
        }
    }
    server.link = 'local'
    const edits = await measureEdits(browser, origin, repeats, 10)
    const summary = summarizeEdits(edits)
    console.table(summary)
    const result = {
        commit: execFileSync('git', ['rev-parse', 'HEAD'], {
            cwd: root,
            encoding: 'utf8',
        }).trim(),
        run: process.env.GITHUB_RUN_ID,
        method: 'Elapsed milliseconds from inserting the viewer bundle or iframe to the first Chromium compositor frame containing both page markers at one CSS pixel per PDF point. Each trial uses a new browser context, a local HTTP server without caching, with brotli for code and byte ranges for PDFs, and a 900 by 960 viewport. Every page is bundled with code splitting. The network link adds 50 ms to every request and shares 10 Mbit/s between them. Viewer order rotates after each round.',
        browser: browser.version(),
        platform: process.platform,
        cpu: cpus()[0]?.model,
        versions: manifest.dependencies,
        documents: documents.map((id) => {
            const bytes = server.bytes(`/${id}/document.pdf`)
            return {
                id,
                bytes: bytes.length,
                sha256: createHash('sha256').update(bytes).digest('hex'),
            }
        }),
        samples,
        edits: {
            method: 'Elapsed milliseconds from inserting the page bundle (open) or from the input event (edit) to the first Chromium compositor frame with the mark of that edit. Each round opens a new browser context per version, route and document and edits it ten times. The server route waits for 50 ms and for the response at 10 Mbit/s.',
            summary,
            samples: edits,
        },
    }
    writeFileSync(
        resolve(output, 'viewer.json'),
        JSON.stringify(result, null, 4) + '\n',
    )
} finally {
    await browser.close()
    server.close()
    await engine.close()
}
