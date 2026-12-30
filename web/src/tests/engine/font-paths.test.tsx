// `fonts` with paths and URLs: read when the engine starts, on the server and
// in a page, with messages that name the font and the file.
import { afterEach, describe, expect, spyOn, test } from 'bun:test'
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import {
    configurePdf,
    createEngine,
    createWorkerEngine,
    Document,
    type EngineOptions,
    Page,
    render,
    Text,
} from '../../index.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'
import { replaceWorker } from '../worker/fake-worker.ts'

const file = 'fixtures/fonts/OpenSans-Variable-Subset.ttf'
const openSans = fixture('fonts/OpenSans-Variable-Subset.ttf')
const letter = (
    <Document>
        <Page>
            <Text className="font-['Open_Sans']">Total</Text>
        </Page>
    </Document>
)

async function renderWith(options: EngineOptions): Promise<Uint8Array> {
    const engine = await createEngine({ defaultFont: false, ...options })
    try {
        return await engine.render(letter)
    } finally {
        await engine.close()
    }
}

/** Answers `fetch` until the test has ended. */
function answer(respond: (url: string) => Response | Promise<Response>) {
    const fetching = spyOn(globalThis, 'fetch').mockImplementation((async (
        input: string | URL,
    ) => respond(String(input))) as unknown as typeof fetch)
    stopAnswering = () => fetching.mockRestore()
    return fetching
}
let stopAnswering: (() => void) | undefined
afterEach(() => {
    stopAnswering?.()
    stopAnswering = undefined
    configurePdf({})
})

describe.each(['native', 'wasm'] as const)('%s', (backend) => {
    test('a path, a URL and the bytes give the same PDF', async () => {
        const fetched = answer(() => new Response(openSans))
        const expected = await renderWith({ backend, fonts: [openSans] })
        expect(pdfText(expected)).toContain('OpenSans')
        const places: readonly (string | URL)[] = [
            file,
            `./${file}`,
            resolve(file),
            pathToFileURL(file),
            pathToFileURL(file).href,
            'https://cdn.example.test/OpenSans.ttf',
            new URL('https://cdn.example.test/OpenSans.ttf'),
        ]
        const pdfs = await Promise.all(
            places.map((place) => renderWith({ backend, fonts: [place] })),
        )
        expect(pdfs.map((pdf) => same(pdf, expected))).toEqual(
            places.map(() => true),
        )
        expect(fetched).toHaveBeenCalledTimes(2)
    })
})

describe('on the server', () => {
    test('paths and bytes keep their order', async () => {
        const mixed = { fonts: [file, notoSans] }
        const bytes = { fonts: [openSans, notoSans] }
        expect(same(await renderWith(mixed), await renderWith(bytes))).toBe(
            true,
        )
    })

    test('a missing file is named with its full path', async () => {
        const missing = 'fonts/Missing.ttf'
        const error = await settle(createEngine({ fonts: [notoSans, missing] }))
        expect(error).toBeInstanceOf(Error)
        expect(error).toMatchObject({
            message: `fonts[1]: there is no file ${resolve(missing)}. A path starts at the working directory`,
            cause: { code: 'ENOENT' },
        })
        const full = resolve(missing)
        expect(String(await settle(createEngine({ fonts: [full] })))).toBe(
            `Error: fonts[0]: there is no file ${full}`,
        )
        expect(
            String(await settle(createEngine({ fonts: ['fixtures/fonts'] }))),
        ).toStartWith(
            `Error: fonts[0]: cannot read ${resolve('fixtures/fonts')}: EISDIR`,
        )
    })

    test('the next render tries a missing file again', async () => {
        const folder = mkdtempSync(join(tmpdir(), 'rentnerpdf-fonts-'))
        try {
            const path = join(folder, 'Brand.ttf')
            configurePdf({ fonts: [path], defaultFont: false })
            expect(String(await settle(render(letter)))).toContain(path)
            copyFileSync(file, path)
            expect(
                same(
                    await render(letter),
                    await renderWith({ fonts: [openSans] }),
                ),
            ).toBe(true)
        } finally {
            rmSync(folder, { recursive: true, force: true })
        }
    })

    test('the size limit counts the file', async () => {
        const options = { fonts: [file], defaultFont: false }
        const limits = { maxFontBytes: openSans.length - 1 }
        await expect(
            createEngine({ ...options, limits }),
        ).rejects.toMatchObject({ code: 'LIMIT_EXCEEDED' })
    })

    test.each([
        [
            'an answer without the font',
            () => new Response('', { status: 404 }),
            'cannot load https://cdn.example.test/Brand.ttf: HTTP 404',
        ],
        [
            'the page of the application',
            () =>
                new Response('<!doctype html>', {
                    headers: { 'Content-Type': 'text/html; charset=utf-8' },
                }),
            'https://cdn.example.test/Brand.ttf is a page and no font; is the file missing on the server?',
        ],
        [
            'no answer',
            () => Promise.reject(new Error('offline')),
            'cannot load https://cdn.example.test/Brand.ttf: offline',
        ],
    ])(
        '%s fails without the query of the URL',
        async (_name, respond, text) => {
            answer(respond)
            const fonts = ['https://cdn.example.test/Brand.ttf?token=secret']
            const error = await settle(createEngine({ fonts }))
            expect(error).toBeInstanceOf(Error)
            expect((error as Error).message).toEndWith(text)
            expect((error as Error).message).not.toContain('secret')
        },
    )

    test('values that are no font are refused', async () => {
        const values: readonly unknown[] = [undefined, null, 12, '', {}]
        const messages = await Promise.all(
            values.map(async (value) =>
                String(
                    await settle(createEngine({ fonts: [value as string] })),
                ),
            ),
        )
        for (const message of messages)
            expect(message).toBe(
                'TypeError: fonts[0] must be the path, the URL or the bytes of a TrueType, OpenType, WOFF2 or WOFF font (Uint8Array, ArrayBuffer or a data URL)',
            )
        const single = file as unknown as string[]
        expect(String(await settle(createEngine({ fonts: single })))).toBe(
            "TypeError: fonts must be a list, such as ['fonts/Brand.ttf']",
        )
        expect(
            String(await settle(createEngine({ fonts: ['https://'] }))),
        ).toBe('TypeError: fonts[0] is no valid URL: https://')
    })

    test('registerFont() still takes no path', async () => {
        const engine = await createEngine()
        try {
            expect(String(await settle(engine.registerFont(file)))).toBe(
                'TypeError: font must be the bytes of a TrueType, OpenType, WOFF2 or WOFF font (Uint8Array, ArrayBuffer or a data URL); read the file first',
            )
        } finally {
            await engine.close()
        }
    })
})

/** Runs `use` with the location of a page and without files. */
async function inPage(
    use: (worker: ReturnType<typeof replaceWorker>) => Promise<void>,
): Promise<void> {
    const scope = globalThis as { location?: { href: string } }
    const previous = scope.location
    const builtin = process.getBuiltinModule.bind(process)
    const worker = replaceWorker()
    scope.location = { href: 'https://app.example.test/letters/new' }
    process.getBuiltinModule = undefined as never
    try {
        await use(worker)
    } finally {
        process.getBuiltinModule = builtin
        if (previous === undefined) delete scope.location
        else scope.location = previous
        worker.restore()
    }
}

describe('in a page', () => {
    test('a path is loaded from the address of the page', async () => {
        await inPage(async ({ started }) => {
            const urls: string[] = []
            answer((url) => {
                urls.push(url)
                return new Response(openSans)
            })
            const fonts = ['/fonts/Brand.woff2', 'Brand.ttf', openSans]
            const starting = createWorkerEngine({ fonts })
            await Bun.sleep(5)
            expect(urls).toEqual([
                'https://app.example.test/fonts/Brand.woff2',
                'https://app.example.test/letters/Brand.ttf',
            ])
            const [worker] = started
            const sent = worker?.init().settings.fonts ?? []
            expect(sent).toHaveLength(3)
            for (const font of sent) expect(same(font, openSans)).toBe(true)
            worker?.ready()
            await (await starting).close()
            expect(worker?.terminated).toBe(true)
        })
    })

    test('opening a document does not wait for a font after an abort', async () => {
        const { layoutInput } = await import('../../viewer/layout-source.ts')
        const fetching = answer(() => new Promise(() => undefined))
        const controller = new AbortController()
        const fonts = ['https://cdn.example.test/Brand.ttf']
        const opening = settle(
            layoutInput({ document: letter, fonts }, controller.signal),
        )
        await Bun.sleep(5)
        controller.abort()
        expect(await opening).toMatchObject({ code: 'ABORTED' })
        const [, init] = fetching.mock.calls[0] ?? []
        expect(init?.signal?.aborted).toBe(true)
    })

    test('a missing font fails and stops the worker', async () => {
        await inPage(async ({ started }) => {
            answer(() => new Response('', { status: 404 }))
            expect(
                String(
                    await settle(
                        createWorkerEngine({ fonts: ['/fonts/Brand.woff2'] }),
                    ),
                ),
            ).toBe(
                'Error: fonts[0]: cannot load https://app.example.test/fonts/Brand.woff2: HTTP 404',
            )
            expect(started[0]?.terminated).toBe(true)
        })
    })
})
