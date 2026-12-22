import { expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { encodeDocument } from '../../engine/encode.ts'
import { image } from '../../ir/factories.ts'
import { nativeBinding } from '../../native/loader.ts'
import { fixture, notoSans } from '../fixtures.ts'

const child = fileURLToPath(
    new URL('./native-completion.child.ts', import.meta.url),
)

for (const runtime of ['node', 'bun']) {
    for (const [mode, marker] of [
        ['idle', 'idle'],
        ['active', 'rendered'],
        ['terminate', 'terminated'],
        ['views', 'views'],
        ['transfer', 'transferred'],
        ['environments', 'separated'],
        ['setters', 'unaffected'],
    ] as const) {
        test(`${runtime} native completion lifecycle (${mode})`, () => {
            const args =
                runtime === 'node'
                    ? ['--experimental-strip-types', child, mode]
                    : [child, mode]
            const result = spawnSync(runtime, args, {
                encoding: 'utf8',
                timeout: 10_000,
            })
            expect(
                {
                    status: result.status,
                    error: result.error,
                    stderr: result.stderr,
                },
                result.stderr,
            ).toMatchObject({
                status: 0,
                error: undefined,
            })
            expect(result.stdout.trim()).toBe(marker)
        }, 12_000)
    }
}

test('mixed raw completions retain their own result, error and input after close', async () => {
    const binding = nativeBinding()
    const engine = new binding.NativeEngine([notoSans], [], { threads: 2 })
    const cancelled = new binding.NativeCancelToken()
    cancelled.cancel()
    const cases = Array.from({ length: 72 }, (_, index) => {
        const label = `document ${index}`
        const json = Buffer.from(
            JSON.stringify({
                v: 1,
                pages: [{ children: [{ t: 'text', text: label }] }],
            }),
        )
        const markup = Buffer.from(
            `<rpdf-document><rpdf-page><rpdf-text>${label}</rpdf-text></rpdf-page></rpdf-document>`,
        )
        const asMarkup = index % 6 >= 2
        const input = asMarkup ? markup : json
        const expected = asMarkup
            ? engine.renderMarkupSync(input)
            : engine.renderSync(input)
        return { input, expected }
    })
    const jobs = cases.map(({ input, expected }, index) => {
        switch (index % 6) {
            case 4:
                return expect(
                    engine.render(input, [], cancelled),
                ).rejects.toMatchObject({ rentnerpdf: { code: 'ABORTED' } })
            case 5:
                return expect(
                    engine.renderDetailed(Buffer.from('{"v":0,"pages":[]}')),
                ).rejects.toMatchObject({
                    code: 'GenericFailure',
                    rentnerpdf: { code: 'INVALID_DOCUMENT', path: 'v' },
                })
        }
        let result: Promise<Buffer>
        switch (index % 6) {
            case 0:
                result = engine.render(input)
                break
            case 1:
                result = engine.renderDetailed(input).then(({ pdf }) => pdf)
                break
            case 2:
                result = engine.renderMarkup(input)
                break
            default:
                result = engine
                    .renderMarkupDetailed(input)
                    .then(({ pdf }) => pdf)
        }
        input.fill(0)
        return result.then((pdf) => expect(pdf.equals(expected)).toBe(true))
    })
    const asset = fixture('images/rgb.png')
    const { ir, assets } = encodeDocument({
        pages: [{ children: [image({ src: asset })] }],
    })
    const expected = engine.renderSync(ir, assets)
    const withAsset = engine.render(ir, assets)
    asset.fill(0)
    engine.close()
    expect(() => engine.render(Buffer.alloc(0))).toThrow('ENGINE_CLOSED')
    expect((await withAsset).equals(expected)).toBe(true)
    await Promise.all(jobs)
})

test('native renders use only the bytes of a view into a shared buffer', async () => {
    const binding = nativeBinding()
    const engine = new binding.NativeEngine([notoSans], [], { threads: 2 })
    try {
        const document = Buffer.from('{"v":1,"pages":[{}]}')
        const backing = new SharedArrayBuffer(document.length + 8)
        const shared = new Uint8Array(backing, 4, document.length)
        shared.set(document)
        const expected = engine.renderSync(document)
        expect(engine.renderSync(shared).equals(expected)).toBe(true)
        const pending = engine.render(shared)
        shared.fill(0)
        const pdf = await pending
        expect(Buffer.isBuffer(pdf)).toBe(true)
        expect(pdf.equals(expected)).toBe(true)
    } finally {
        engine.close()
    }
})

test('raw renders report their progress before they settle', async () => {
    const binding = nativeBinding()
    const engine = new binding.NativeEngine([notoSans], [], { threads: 2 })
    const json = Buffer.from(
        JSON.stringify({
            v: 1,
            pages: [{ children: [{ t: 'text', text: 'progress' }] }],
        }),
    )
    const updates: number[][] = []
    const started = performance.now()
    const pdf = await engine.render(json, [], undefined, (...update) => {
        updates.push(update)
    })
    const elapsed = performance.now() - started
    expect(pdf.subarray(0, 5).toString()).toBe('%PDF-')
    // The end comes before the promise settles; a render within the first
    // 100 ms reports nothing else.
    expect(updates.at(-1)).toEqual([4, 1, 1, 1])
    if (elapsed < 100) expect(updates).toHaveLength(1)
    // A callback that throws changes nothing for the render.
    const thrown = await engine.renderDetailed(json, [], undefined, () => {
        throw new Error('ignored')
    })
    expect(thrown.pageCount).toBe(1)
    expect(() => engine.render(json, [], undefined, 'later' as never)).toThrow(
        'the progress callback must be a function',
    )
    engine.close()
})
