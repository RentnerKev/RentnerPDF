import { expect, test } from 'bun:test'
import { openPdf } from '@rentnerkev/pdf/viewer'
import { fixture } from '../fixtures.ts'

test('the bundled worker owns just the PDF view and reopens it after aborting a raster', async () => {
    const bytes = fixture('pdf/letterhead.pdf')
    const buffer = new Uint8Array(bytes.length + 20)
    buffer.set(bytes, 10)
    const opening = openPdf(buffer.subarray(10, -10), { cacheBytes: 0 })
    buffer.fill(0)
    const pdf = await opening
    try {
        expect(pdf.pageCount).toBe(1)
        const controller = new AbortController()
        const pending = pdf.renderPage(0, {
            scale: 3,
            signal: controller.signal,
        })
        await Promise.resolve()
        controller.abort()
        await expect(pending).rejects.toMatchObject({ code: 'ABORTED' })
        await expect(pdf.renderPage(0, { scale: 100 })).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
        })
        const frame = await pdf.renderPage(0)
        expect(frame.width).toBe(Math.ceil(pdf.getPageSize(0).width))
        expect(frame.rgba.some((value) => value !== 255)).toBe(true)
    } finally {
        pdf.close()
    }
})

test('direct preview lays out text and SVG on mixed-size pages without opening a PDF', async () => {
    const pdf = await openPdf({
        document: {
            pages: [
                {
                    size: { width: 120, height: 54 },
                    children: [{ t: 'text', text: 'Invoice' }],
                },
                {
                    size: { width: 64, height: 48 },
                    children: [
                        {
                            t: 'svg',
                            src: '<svg width="20" height="20" xmlns="http://www.w3.org/2000/svg"><rect fill="#00ff00" width="20" height="20"/></svg>',
                        },
                    ],
                },
            ],
        },
    })
    try {
        expect(pdf.pageCount).toBe(2)
        expect(pdf.getPageSize(1)).toEqual({ width: 64, height: 48 })
        const [text, graphic] = await Promise.all([
            pdf.renderPage(0),
            pdf.renderPage(1, { scale: 2 }),
        ])
        expect(text.rgba.some((value) => value !== 255)).toBe(true)
        expect([graphic.width, graphic.height]).toEqual([128, 96])
        expect([...graphic.rgba.subarray(0, 4)]).toEqual([0, 255, 0, 255])
    } finally {
        pdf.close()
    }
})
