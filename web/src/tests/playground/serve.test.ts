// The playground server: static files from 127.0.0.1 only, and with `dev`
// the development API for the playground's own page: server-sent events
// after rebuilds and the app files it previews.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createAppFiles } from '../../../../scripts/playground/app-files.ts'
import { createDevEventStream } from '../../../../scripts/playground/events.ts'
import { servePlayground } from '../../../../scripts/playground/serve.ts'
import type {
    AppFiles,
    DevEventStream,
} from '../../../../scripts/playground/Types/playground.ts'

let directory: string
let staticServer: ReturnType<typeof servePlayground>
let devServer: ReturnType<typeof servePlayground>
let events: DevEventStream
let appFiles: AppFiles

beforeAll(async () => {
    directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-playground-server-'))
    const site = join(directory, 'site')
    const app = join(directory, 'app')
    await mkdir(site)
    await mkdir(join(app, 'src'), { recursive: true })
    await writeFile(join(site, 'index.html'), '<p>Playground</p>')
    await writeFile(join(directory, 'secret.txt'), 'outside the build')
    await writeFile(join(app, 'package.json'), '{ "name": "app" }')
    await writeFile(
        join(app, 'src/letter.tsx'),
        "import { Document } from '@rentnerkev/pdf'\nexport default <Document />\n",
    )
    staticServer = servePlayground({ dir: site, port: 0 })
    events = createDevEventStream()
    appFiles = createAppFiles({ files: [join(app, 'src/letter.tsx')] })
    devServer = servePlayground({
        dir: site,
        port: 0,
        dev: { events, appFiles },
    })
})

afterAll(async () => {
    events?.close()
    appFiles?.close()
    await staticServer?.stop(true)
    await devServer?.stop(true)
    if (directory !== undefined) {
        await rm(directory, { recursive: true, force: true })
    }
})

const at = (server: ReturnType<typeof servePlayground>, path: string) =>
    `http://127.0.0.1:${server.port}${path}`

describe('servePlayground', () => {
    test('serves the built files and nothing outside them', async () => {
        const page = await fetch(at(staticServer, '/'))
        expect(page.status).toBe(200)
        expect(await page.text()).toBe('<p>Playground</p>')
        const responses = await Promise.all(
            ['/..%2fsecret.txt', '/..%5csecret.txt', '/missing.js'].map(
                (path) => fetch(at(staticServer, path)),
            ),
        )
        expect(responses.map((response) => response.status)).toEqual([
            404, 404, 404,
        ])
        await Promise.all(responses.map((response) => response.text()))
    })

    test('a static server has no development API and takes no writes', async () => {
        const api = await fetch(at(staticServer, '/api/events'))
        expect(api.status).toBe(404)
        await api.text()
        const post = await fetch(at(staticServer, '/'), {
            method: 'POST',
            body: 'x',
        })
        expect(post.status).toBe(405)
        await post.text()
    })

    test('answers local host names only', async () => {
        const target = new URL(at(staticServer, '/'))
        const response = await staticServer.fetch(
            new Request(target.href, { headers: { host: 'example.com' } }),
        )
        expect(response.status).toBe(403)
    })
})

describe('development API', () => {
    test('streams the events sent after a page connected', async () => {
        const controller = new AbortController()
        const response = await fetch(at(devServer, '/api/events'), {
            signal: controller.signal,
        })
        expect(response.headers.get('content-type')).toContain(
            'text/event-stream',
        )
        const reader = response.body?.getReader()
        if (reader === undefined) throw new Error('no event stream')
        const decoder = new TextDecoder()
        let received = ''
        const read = async (until: string): Promise<void> => {
            while (!received.includes(until)) {
                // oxlint-disable-next-line no-await-in-loop -- one chunk after another
                const { done, value } = await reader.read()
                if (done) throw new Error(`the stream ended before ${until}`)
                received += decoder.decode(value, { stream: true })
            }
        }
        await read('retry:')
        expect(events.size).toBe(1)
        events.send('reload', {})
        events.send('app-file', { id: 'src-letter-tsx', version: 2 })
        await read('event: app-file')
        expect(received).toContain('event: reload\ndata: {}\n\n')
        expect(received).toContain(
            'event: app-file\ndata: {"id":"src-letter-tsx","version":2}\n\n',
        )
        controller.abort()
        await reader.cancel().catch(() => undefined)
    })

    test('serves the app files, their modules and their sources', async () => {
        const list = await fetch(at(devServer, '/api/app-files'))
        expect(await list.json()).toEqual([
            { id: 'src-letter-tsx', file: 'src/letter.tsx', version: 1 },
        ])
        const build = (await (
            await fetch(at(devServer, '/api/app-files/src-letter-tsx'))
        ).json()) as { ok: boolean; module: string }
        expect(build).toMatchObject({ ok: true, files: ['src/letter.tsx'] })
        const module = await fetch(at(devServer, build.module))
        expect(module.headers.get('content-type')).toContain('javascript')
        expect(await module.text()).toContain('"src/letter.tsx"')
        const source = await fetch(
            at(
                devServer,
                '/api/app-files/src-letter-tsx/source?file=src/letter.tsx',
            ),
        )
        expect(await source.text()).toContain('<Document />')
        const refused = await Promise.all(
            [
                '/api/app-files/src-letter-tsx/source?file=package.json',
                '/api/app-files/src-letter-tsx/source?file=../secret.txt',
                '/api/app-files/unknown',
                '/api/app-files/src-letter-tsx/7/module.js',
            ].map((path) => fetch(at(devServer, path))),
        )
        expect(refused.map((response) => response.status)).toEqual([
            404, 404, 404, 404,
        ])
        await Promise.all(refused.map((response) => response.text()))
    })

    test('refuses requests from other sites', async () => {
        const response = await fetch(at(devServer, '/api/app-files'), {
            headers: { 'sec-fetch-site': 'cross-site' },
        })
        expect(response.status).toBe(403)
        await response.text()
    })
})
