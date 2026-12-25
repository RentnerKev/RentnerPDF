import { afterAll, beforeAll, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import type { Server } from 'bun'
import {
    basePath,
    parsePlaygroundOptions,
    serveStatic,
} from '../scripts/playground-e2e.ts'

let work: string
let server: Server<undefined>

beforeAll(() => {
    work = mkdtempSync(join(tmpdir(), 'rentnerpdf-static-'))
    const build = join(work, 'site', basePath)
    mkdirSync(join(build, 'lib/pkg'), { recursive: true })
    writeFileSync(join(build, 'index.html'), '<!doctype html>')
    writeFileSync(join(build, 'lib/main.js'), 'export {}')
    writeFileSync(join(build, 'lib/pkg/engine.wasm'), new Uint8Array([0, 97]))
    writeFileSync(join(work, 'secret.txt'), 'outside the site')
    server = serveStatic(join(work, 'site'), 0)
})

afterAll(async () => {
    await server?.stop(true)
    if (work !== undefined) rmSync(work, { recursive: true, force: true })
})

function get(path: string): Promise<Response> {
    return fetch(`http://127.0.0.1:${server.port}${path}`, {
        redirect: 'manual',
    })
}

test('parses options with both browsers by default', () => {
    expect(parsePlaygroundOptions([])).toEqual({
        browsers: ['chromium', 'firefox'],
        installBrowsers: false,
        withDependencies: false,
    })
    expect(
        parsePlaygroundOptions([
            '--browser',
            'chromium',
            '--install-browsers',
            '--with-deps',
            '--artifacts',
            'results',
        ]),
    ).toEqual({
        browsers: ['chromium'],
        installBrowsers: true,
        withDependencies: true,
        artifacts: resolve('results'),
    })
    expect(() => parsePlaygroundOptions(['--browser', 'webkit'])).toThrow(
        'Unsupported --browser',
    )
})

test('the static server serves the build below the subpath', async () => {
    const page = await get(basePath)
    expect(page.status).toBe(200)
    expect(page.headers.get('content-type')).toContain('text/html')
    expect(await page.text()).toBe('<!doctype html>')
    const script = await get(`${basePath}lib/main.js`)
    expect(script.headers.get('content-type')).toContain('javascript')
    await script.text()
    const wasm = await get(`${basePath}lib/pkg/engine.wasm`)
    expect(wasm.headers.get('content-type')).toBe('application/wasm')
    await wasm.arrayBuffer()
    const folder = await get(basePath.slice(0, -1))
    expect(folder.status).toBe(301)
    expect(folder.headers.get('location')).toBe(basePath)
})

test('the static server serves nothing else', async () => {
    const responses = await Promise.all(
        [
            '/',
            '/index.html',
            `${basePath}missing.js`,
            `${basePath}..%2f..%2fsecret.txt`,
            '/..%2fsecret.txt',
            `${basePath}%E0%A4%A`,
        ].map(get),
    )
    expect(responses.map((response) => response.status)).toEqual([
        404, 404, 404, 404, 404, 404,
    ])
    await Promise.all(responses.map((response) => response.text()))
})
