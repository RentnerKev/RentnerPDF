import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { cpus } from 'node:os'
import { resolve } from 'node:path'
import { text } from 'node:stream/consumers'
import { chromium, type Browser } from 'playwright'
import { PNG } from 'pngjs'
import { editBundle, editVersions } from './edit-bundles.ts'
import {
    measureEdits,
    previewEngine,
    previewResponse,
    summarizeEdits,
} from './edit.ts'
import manifest from './package.json' with { type: 'json' }

const root = resolve(import.meta.dirname, '../..')
const output = resolve(root, 'benchmarks/results/viewer')
const viewers = ['rentner', 'iframe', 'react-pdf', 'pdfjs'] as const
const documents = ['s2', 's3', 's12'] as const
type Viewer = (typeof viewers)[number]

const files = new Map<string, { bytes: Buffer; type: string }>()
function serve(name: string, type: string, path: string) {
    files.set('/' + name, { bytes: readFileSync(path), type })
}
for (const name of viewers) {
    if (name !== 'iframe')
        serve(name + '.js', 'text/javascript', resolve(output, name + '.js'))
}
for (const id of documents)
    serve(id + '/document.pdf', 'application/pdf', resolve(output, id + '.pdf'))
for (const name of ['rentnerpdf_viewer.js', 'rentnerpdf_viewer.wasm']) {
    serve(
        'wasm/pkg/' + name,
        name.endsWith('.js') ? 'text/javascript' : 'application/wasm',
        resolve(root, 'web/src/wasm/pkg', name),
    )
}
serve(
    'pdf.worker.min.mjs',
    'text/javascript',
    resolve(
        import.meta.dirname,
        'node_modules/pdfjs-dist/build/pdf.worker.min.mjs',
    ),
)
const typeOf = (name: string): string =>
    name.endsWith('.js')
        ? 'text/javascript'
        : name.endsWith('.wasm')
          ? 'application/wasm'
          : 'application/octet-stream'
for (const version of editVersions)
    for (const [from, to] of [
        [editBundle(version), ''],
        [version.wasm, 'wasm/pkg/'],
        [resolve(version.dist, 'fonts'), 'fonts/'],
    ] as const)
        for (const name of readdirSync(from))
            serve(
                `${version.name}/${to}${name}`,
                typeOf(name),
                resolve(from, name),
            )

const engine = await previewEngine()
const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://localhost')
    if (url.pathname === '/preview') {
        void (async () => {
            try {
                response.end(await previewResponse(engine, await text(request)))
            } catch (error) {
                console.error(error)
                response.writeHead(500).end()
            }
        })()
        return
    }
    if (
        url.pathname === '/edit/' ||
        documents.some((id) => url.pathname === '/' + id + '/')
    ) {
        response.writeHead(200, { 'Content-Type': 'text/html' })
        response.end(
            '<!doctype html><style>*{margin:0;border:0}html,body,#viewer,iframe{width:100%;height:100%}#viewer>section{height:100%!important;max-height:none!important}</style><div id="viewer"></div>',
        )
        return
    }
    const file = files.get(url.pathname)
    if (!file) {
        response.writeHead(404).end()
        return
    }
    response.writeHead(200, {
        'Content-Type': file.type,
        'Content-Length': file.bytes.length,
        'Cache-Control': 'no-store',
    })
    response.end(file.bytes)
})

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
    id: (typeof documents)[number],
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
        const start = await page.evaluate((name) => {
            const begin = performance.timeOrigin + performance.now()
            if (name === 'iframe') {
                const frame = document.createElement('iframe')
                frame.src = 'document.pdf#toolbar=0&navpanes=0&zoom=75'
                document.getElementById('viewer')!.append(frame)
            } else {
                const script = document.createElement('script')
                script.type = 'module'
                script.src = '/' + name + '.js'
                document.head.append(script)
            }
            return begin
        }, viewer)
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

await new Promise<void>((ready) => server.listen(0, '127.0.0.1', ready))
const address = server.address()
if (!address || typeof address === 'string')
    throw new Error('No benchmark port')
const browser = await chromium.launch({ channel: 'chromium', headless: true })
try {
    const samples = []
    const repeats = process.argv.includes('--quick') ? 1 : 12
    for (let round = 0; round < repeats; round++) {
        for (const id of documents) {
            for (let i = 0; i < viewers.length; i++) {
                const viewer = viewers[(round + i) % viewers.length]!
                // oxlint-disable-next-line no-await-in-loop -- never benchmark two viewers at once
                const ms = await sample(
                    browser,
                    'http://127.0.0.1:' + address.port,
                    viewer,
                    id,
                )
                console.log(round, id, viewer, ms)
                samples.push({ round, id, viewer, ms })
            }
        }
    }
    const edits = await measureEdits(
        browser,
        'http://127.0.0.1:' + address.port,
        repeats,
        10,
    )
    const summary = summarizeEdits(edits)
    console.table(summary)
    const result = {
        commit: execFileSync('git', ['rev-parse', 'HEAD'], {
            cwd: root,
            encoding: 'utf8',
        }).trim(),
        run: process.env.GITHUB_RUN_ID,
        method: 'Elapsed milliseconds from inserting the viewer bundle or iframe to the first Chromium compositor frame containing both page markers at one CSS pixel per PDF point. Each trial uses a new browser context, a local HTTP server without caching and a 900 by 960 viewport. Viewer order rotates after each round.',
        browser: browser.version(),
        platform: process.platform,
        cpu: cpus()[0]?.model,
        versions: manifest.dependencies,
        documents: documents.map((id) => {
            const bytes = files.get('/' + id + '/document.pdf')!.bytes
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
