import { describe, expect, test } from 'bun:test'
import { createEngine, type EngineOptions } from '../../index.ts'
import { createWorkerEngine, serveRenderWorker } from '../../worker.ts'
import { fixture, fixtureDocument, notoSans, pdfText } from '../fixtures.ts'

const options: EngineOptions = {
    fonts: [
        fixture('fonts/NotoSansCJKsc-Subset.otf'),
        fixture('fonts/NotoSansCJKjp-Subset.otf'),
        notoSans,
        fixture('fonts/OpenSans-Variable-Subset.ttf'),
    ],
    defaultFont: false,
    fontFallback: [
        { script: 'Hani', language: 'ja', families: ['Noto Sans CJK JP'] },
        { script: 'Hani', language: 'zh-Hans', families: ['Noto Sans CJK SC'] },
        { script: 'Latn', families: ['Open Sans'] },
    ],
}

describe('script font fallback', () => {
    test('selects the same faces and output natively, in WebAssembly and in the worker', async () => {
        const document = fixtureDocument('script-font-fallback', 'text')
        using native = await createEngine({ ...options, backend: 'native' })
        using wasm = await createEngine({ ...options, backend: 'wasm' })
        const channel = new MessageChannel()
        serveRenderWorker(channel.port2)
        await using worker = await createWorkerEngine({
            ...options,
            worker: channel.port1,
        })
        const [reference, ...results] = await Promise.all([
            native.renderDetailed(document),
            wasm.renderDetailed(document),
            worker.renderDetailed(document),
        ])
        expect(reference.warnings).toEqual([])
        expect(reference.pageCount).toBe(1)
        for (const name of [
            '+NotoSansCJKjp-Regular',
            '+NotoSansCJKsc-Regular',
            '+OpenSans-Regular',
        ]) {
            expect(pdfText(reference.pdf)).toContain(name)
        }
        for (const result of results) {
            expect(result.warnings).toEqual([])
            expect(result.pageCount).toBe(reference.pageCount)
            expect(Buffer.compare(result.pdf, reference.pdf)).toBe(0)
        }
    })

    for (const backend of ['native', 'wasm'] as const) {
        test(`reports invalid language ranges in the ${backend} engine`, async () => {
            await expect(
                createEngine({
                    backend,
                    defaultFont: false,
                    fontFallback: [
                        {
                            script: 'Hani',
                            language: 'ja_JP',
                            families: ['Noto Sans CJK JP'],
                        },
                    ],
                }),
            ).rejects.toMatchObject({
                code: 'INVALID_DOCUMENT',
                path: 'fontFallback[0].language',
            })
        })
    }
})
