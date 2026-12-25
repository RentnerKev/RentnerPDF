import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { cpus } from 'node:os'
import { resolve } from 'node:path'
import { text } from 'node:stream/consumers'
import { chromium } from 'playwright'
import {
    editBundle,
    otherBundle,
    pageImports,
    versions,
    viewerBundle,
    type OtherViewer,
    type PackageVersion,
} from './bundles.ts'
import { documentIds, documents } from './documents.ts'
import { drawingMethod, measureDrawing } from './drawing.ts'
import {
    measureEdits,
    previewEngine,
    previewResponse,
    summarizeEdits,
} from './edit.ts'
import {
    firstPageMethod,
    sampleFirstPage,
    visits,
    type ViewerPage,
    type Visit,
} from './first-page.ts'
import manifest from './package.json' with { type: 'json' }
import { PageServer } from './server.ts'

const root = resolve(import.meta.dirname, '../..')
const output = resolve(root, 'benchmarks/results/viewer')
/** The samples name the current version after the package. */
function label({ name }: PackageVersion) {
    return name === 'current' ? 'rentner' : name
}
const viewers: readonly (readonly [string, ViewerPage])[] = [
    ...versions.map(
        (version) => [label(version), packagePage(version)] as const,
    ),
    ['iframe', {}],
    ['react-pdf', otherPage('react-pdf')],
    ['pdfjs', otherPage('pdfjs')],
]

function packagePage(version: PackageVersion): ViewerPage {
    const base = `/${version.name}/`
    return {
        script: `${base}viewer/rentner.js`,
        imports: pageImports(viewerBundle(version), 'rentner').map(
            (file) => `${base}viewer/${file}`,
        ),
        engine: { url: `${base}wasm/pkg/rentnerpdf_viewer.wasm`, as: 'fetch' },
    }
}

function otherPage(name: OtherViewer): ViewerPage {
    return {
        script: `/${name}/${name}.js`,
        imports: pageImports(otherBundle(name), name).map(
            (file) => `/${name}/${file}`,
        ),
        engine: { url: '/pdf.worker.min.mjs', as: 'script' },
    }
}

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
    if (path !== '/edit/' && !documentIds.some((id) => path === `/${id}/`))
        return false
    response.writeHead(200, { 'Content-Type': 'text/html' })
    response.end(
        '<!doctype html><style>*{margin:0;border:0}html,body,#viewer,iframe{width:100%;height:100%}#viewer>section{height:100%!important;max-height:none!important}</style><div id="viewer"></div>',
    )
    return true
})
for (const name of ['react-pdf', 'pdfjs'] as const)
    server.addFolder(`/${name}/`, otherBundle(name))
for (const id of documentIds)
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

const origin = await server.listen()
const browser = await chromium.launch({ channel: 'chromium', headless: true })
try {
    const samples = []
    const repeats = process.argv.includes('--quick') ? 1 : 12
    for (const visit of Object.keys(visits) as Visit[]) {
        for (let round = 0; round < repeats; round++) {
            for (const id of visits[visit]) {
                for (let i = 0; i < viewers.length; i++) {
                    const [viewer, page] =
                        viewers[(round + i) % viewers.length]!
                    // The browser has its own viewer already.
                    if (visit === 'preload' && viewer === 'iframe') continue
                    // eslint-disable-next-line no-await-in-loop -- never benchmark two viewers at once
                    const ms = await sampleFirstPage(
                        browser,
                        server,
                        `${origin}/${id}/`,
                        page,
                        visit,
                    )
                    console.log(visit, round, id, viewer, ms)
                    samples.push({ link: visit, round, id, viewer, ms })
                }
            }
        }
    }
    server.link = 'local'
    const drawing = await measureDrawing(
        browser,
        origin,
        {
            ...Object.fromEntries(
                versions.map((version) => [
                    label(version),
                    `/${version.name}/viewer/draw-rentner.js`,
                ]),
            ),
            pdfjs: '/pdfjs/draw-pdfjs.js',
        },
        repeats,
    )
    const edits = await measureEdits(browser, origin, repeats, 10)
    const summary = summarizeEdits(edits)
    console.table(summary)
    const result = {
        commit: execFileSync('git', ['rev-parse', 'HEAD'], {
            cwd: root,
            encoding: 'utf8',
        }).trim(),
        run: process.env.GITHUB_RUN_ID,
        method: firstPageMethod,
        browser: browser.version(),
        platform: process.platform,
        cpu: cpus()[0]?.model,
        versions: manifest.dependencies,
        documents: documentIds.map((id) => {
            const bytes = server.bytes(`/${id}/document.pdf`)
            return {
                id,
                writer: documents[id].writer,
                bytes: bytes.length,
                sha256: createHash('sha256').update(bytes).digest('hex'),
            }
        }),
        samples,
        drawing: { method: drawingMethod, samples: drawing },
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
