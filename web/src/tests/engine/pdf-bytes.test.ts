import { expect, test } from 'bun:test'
import { createEngine } from '../../index.ts'
import { pdfBytes } from '../../engine/render-result.ts'

const hello = { pages: [{ children: [{ t: 'text' as const, text: 'Hallo' }] }] }

test('passes ArrayBuffer-backed bytes through and copies shared ones', () => {
    const owned = new Uint8Array([1, 2, 3])
    expect(pdfBytes(owned)).toBe(owned)
    const shared = new Uint8Array(new SharedArrayBuffer(3))
    shared.set([4, 5, 6])
    const copy = pdfBytes(shared)
    expect(copy).not.toBe(shared)
    expect(copy.buffer).toBeInstanceOf(ArrayBuffer)
    expect([...copy]).toEqual([4, 5, 6])
})

test('every render path returns ArrayBuffer-backed bytes', async () => {
    const engine = await createEngine({ backend: 'native' })
    const results = [
        await engine.render(hello),
        engine.renderSync(hello),
        (await engine.renderDetailed(hello)).pdf,
    ]
    for (const pdf of results) {
        expect(pdf.buffer).toBeInstanceOf(ArrayBuffer)
        expect(new Response(pdf).headers).toBeDefined()
    }
})
