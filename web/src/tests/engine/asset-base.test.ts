// `EngineOptions.assetBaseUrl`: how the base resolves, the default fonts
// read over HTTP from it, and, in a process of its own (the WebAssembly
// engine loads once per realm), the glue and module read from a copy of
// the package's files.
import { afterAll, describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { appendFileSync, cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { resolveAssetBaseUrl } from '../../engine/asset-base.ts'
import { createEngine, type DocumentInput } from '../../index.ts'
import { notoSans } from '../fixtures.ts'

const hello: DocumentInput = {
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}

const fonts = fileURLToPath(new URL('../../fonts/', import.meta.url))

const temporary: string[] = []

afterAll(() => {
    for (const path of temporary) rmSync(path, { recursive: true, force: true })
})

/** Serves `fonts/` of the package under `/assets/`; other paths are 404. */
function serveFonts() {
    return Bun.serve({
        port: 0,
        hostname: '127.0.0.1',
        fetch(request) {
            const { pathname } = new URL(request.url)
            const name = /^\/assets\/fonts\/([\w-]+\.ttf)$/.exec(pathname)?.[1]
            return name === undefined
                ? new Response('Not Found', { status: 404 })
                : new Response(Bun.file(join(fonts, name)))
        },
    })
}

describe('assetBaseUrl', () => {
    test('resolves to an absolute directory URL', () => {
        expect(resolveAssetBaseUrl(undefined)).toBeUndefined()
        expect(resolveAssetBaseUrl('https://cdn.example.test/pdf')).toBe(
            'https://cdn.example.test/pdf/',
        )
        expect(
            resolveAssetBaseUrl(new URL('https://cdn.example.test/pdf/')),
        ).toBe('https://cdn.example.test/pdf/')
    })

    test('resolves relative URLs against the location of the realm', () => {
        const scope = globalThis as { location?: { href: string } }
        const previous = scope.location
        scope.location = { href: 'https://app.example.test/editor/page' }
        try {
            expect(resolveAssetBaseUrl('/rentnerpdf')).toBe(
                'https://app.example.test/rentnerpdf/',
            )
            expect(resolveAssetBaseUrl('static/pdf/')).toBe(
                'https://app.example.test/editor/static/pdf/',
            )
        } finally {
            if (previous === undefined) delete scope.location
            else scope.location = previous
        }
    })

    test('rejects a relative URL without a location', async () => {
        expect(() => resolveAssetBaseUrl('/rentnerpdf/')).toThrow(TypeError)
        await expect(
            createEngine({ assetBaseUrl: '/rentnerpdf/' }),
        ).rejects.toThrow(/assetBaseUrl must be an absolute URL/)
    })

    test('loads the default fonts from it', async () => {
        await using server = serveFonts()
        const fromBase = await createEngine({
            assetBaseUrl: new URL('/assets', server.url),
        })
        const bundled = await createEngine()
        expect(Array.from(await fromBase.render(hello))).toEqual(
            Array.from(await bundled.render(hello)),
        )
        await Promise.all([fromBase.close(), bundled.close()])
    })

    test('names the directory it could not read', async () => {
        await using server = serveFonts()
        const base = new URL('/missing/', server.url)
        const error = await createEngine({ assetBaseUrl: base }).catch(
            (reason: unknown) => reason,
        )
        expect(error).toBeInstanceOf(Error)
        expect(error).toMatchObject({
            message: expect.stringContaining(
                `Cannot read the default fonts from ${base.href}fonts/`,
            ),
            cause: expect.objectContaining({
                message: expect.stringContaining('HTTP 404'),
            }),
        })
        // Fonts passed explicitly need no default fonts.
        const own = await createEngine({
            assetBaseUrl: base,
            defaultFont: false,
            fonts: [notoSans],
        })
        expect((await own.render(hello)).byteLength).toBeGreaterThan(0)
        await own.close()
    })

    test('loads the WebAssembly engine from it', () => {
        const copy = mkdtempSync(join(tmpdir(), 'rentnerpdf-assets-'))
        temporary.push(copy)
        cpSync(
            fileURLToPath(new URL('../../wasm/pkg/', import.meta.url)),
            join(copy, 'wasm/pkg'),
            { recursive: true },
        )
        cpSync(fonts, join(copy, 'fonts'), { recursive: true })
        // Marks the copy, so the child can tell which glue it loaded.
        appendFileSync(
            join(copy, 'wasm/pkg/rentnerpdf_wasm.js'),
            '\nexport const loadedFrom = import.meta.url\n',
        )
        const run = spawnSync(
            process.execPath,
            [
                fileURLToPath(
                    new URL('./asset-base.child.ts', import.meta.url),
                ),
                pathToFileURL(copy).href,
            ],
            { encoding: 'utf8', timeout: 120_000 },
        )
        expect(run.stderr).toBe('')
        expect(JSON.parse(run.stdout)).toEqual({
            backend: 'wasm',
            glue: pathToFileURL(join(copy, 'wasm/pkg/rentnerpdf_wasm.js')).href,
            sameBytes: true,
        })
    })
})
