// Page export on both backends: they write the same bytes, keep the order and
// rotation of the selection and refuse the same input. What the pages keep is
// tested in `core/tests/page_export.rs`.
import { describe, expect, test } from 'bun:test'
import {
    Anchor,
    createEngine,
    Document,
    type Engine,
    exportPages,
    Link,
    Page,
    type PageSelection,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { fixture, pageCount, pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'

const engines: Engine[] = await Promise.all(
    (['native', 'wasm'] as const).map((backend) => createEngine({ backend })),
)
const [engine] = engines as [Engine, Engine]

/** Three pages of different sizes, a link from the first to the last. */
const source = await engine.render(
    <Document
        title="Three pages"
        formFields={[
            {
                type: 'text',
                name: 'city',
                label: 'City',
                page: 2,
                rect: { x: 20, y: 20, width: 120, height: 20 },
                value: 'Sample town',
            },
        ]}
    >
        <Page size="A4">
            <Link href="#last">
                <Text>To the last page</Text>
            </Link>
        </Page>
        <Page size="A5">
            <Text>Second</Text>
        </Page>
        <Page size={{ width: 298, height: 420 }}>
            <Anchor id="last" />
            <Text>Last</Text>
        </Page>
    </Document>,
)

/** Size and rotation of every page, in page order. */
const pageBoxes = (pdf: Uint8Array): string[] =>
    [
        ...pdfText(pdf).matchAll(
            /\/Type\/Page\/Parent[^/]*\/MediaBox\[([^\]]*)\](?:\/Rotate (\d+))?/g,
        ),
    ].map(([, box = '', rotation = '0']) => {
        const [, , width = 0, height = 0] = box.split(' ').map(Number)
        return `${Math.round(width)}x${Math.round(height)} ${rotation}`
    })

/** The result of both backends, which must agree. */
const exported = async (
    pages: readonly PageSelection[],
): Promise<Uint8Array> => {
    const [native, wasm] = await Promise.all(
        engines.map((each) => each.exportPages(source, { pages })),
    )
    expect(Buffer.compare(native!, wasm!)).toBe(0)
    return native!
}

describe('exportPages', () => {
    test('keeps the order and adds the rotation', async () => {
        const pdf = await exported([
            { pageIndex: 2, rotate: 90 },
            { from: 0, to: 1, rotate: 180 },
        ])
        expect(pageCount(pdf)).toBe(3)
        expect(pageBoxes(pdf)).toEqual([
            '298x420 90',
            '595x842 180',
            '420x595 180',
        ])
        // An export is a PDF like any other: turn a page back.
        const again = await engine.exportPages(pdf, {
            pages: [{ pageIndex: 0, rotate: 270 }],
        })
        expect(pageBoxes(again)).toEqual(['298x420 0'])
    })

    test('keeps links and fields of the exported pages only', async () => {
        const linked = pdfText(await exported([2, 0]))
        expect(linked).toContain('/Subtype/Link')
        expect(linked).not.toContain('(Sample town)')
        expect(pdfText(await exported([0]))).not.toContain('/Subtype/Link')
        const form = pdfText(await exported([1]))
        expect(form).toContain('/AcroForm')
        expect(form).toContain('/T(city)')
    })

    test('the default engine reads an ArrayBuffer and leaves it alone', async () => {
        const buffer = source.slice().buffer
        const pdf = await exportPages(buffer, { pages: [1] })
        expect(pdf.buffer).toBeInstanceOf(ArrayBuffer)
        expect(Buffer.compare(pdf, await exported([1]))).toBe(0)
        expect(Buffer.compare(new Uint8Array(buffer), source)).toBe(0)
    })

    test('reads entries that are no plain objects', async () => {
        class Selected {
            readonly #page: number
            constructor(page: number) {
                this.#page = page
            }
            get pageIndex(): number {
                return this.#page
            }
        }
        const inherited = Object.create({ from: 0, to: 1 }) as PageSelection
        expect(pageBoxes(await exported([new Selected(2), inherited]))).toEqual(
            ['298x420 0', '595x842 0', '420x595 0'],
        )
    })

    test('names the entry of an invalid selection', async () => {
        const cases: [pages: unknown, path: string, message: string][] = [
            [[], 'pages', 'select at least one page to export'],
            [[0, 3], 'pages[1]', 'the document has 3 pages'],
            [[0, { from: 0, to: 1 }], 'pages[1]', 'more than once'],
            [[{ from: 2, to: 1 }], 'pages[0]', 'before its start'],
            [[-1], 'pages[0]', 'by its index from 0'],
            [[1.5], 'pages[0]', 'by its index from 0'],
            [[{ from: 1 }], 'pages[0]', 'by its index from 0'],
            [[2 ** 32], 'pages[0]', 'by its index from 0'],
            [[{ pageIndex: 0, rotate: 45 }], 'pages[0]', 'rotate must be'],
            [[{ pageIndex: 0, rotate: '90' }], 'pages[0]', 'rotate must be'],
            [['1'], 'pages[0]', 'by its index from 0'],
            [[null], 'pages[0]', 'by its index from 0'],
            ['0-2', 'pages', 'must be an array'],
        ]
        for (const each of engines) {
            for (const [pages, path, message] of cases) {
                // oxlint-disable-next-line no-await-in-loop -- one case at a time
                const error = await settle(
                    each.exportPages(source, {
                        pages: pages as readonly PageSelection[],
                    }),
                )
                expect(error).toBeInstanceOf(RentnerPdfError)
                expect(error).toMatchObject({
                    code: 'INVALID_PAGE_SELECTION',
                    path,
                })
                expect((error as Error).message).toContain(message)
            }
        }
    })

    test('refuses files it cannot read and files beyond the limits', async () => {
        for (const each of engines) {
            // oxlint-disable-next-line no-await-in-loop -- one engine at a time
            const errors = await Promise.all(
                [fixture('images/rgb.png'), source.subarray(0, 40)].map(
                    (file) => settle(each.exportPages(file, { pages: [0] })),
                ),
            )
            for (const error of errors) {
                expect(error).toMatchObject({ code: 'UNSUPPORTED_PDF' })
            }
        }
        const limited = await Promise.all(
            (['native', 'wasm'] as const).map(async (backend) => {
                await using small = await createEngine({
                    backend,
                    limits: { maxAssetBytes: 100 },
                })
                // Awaited here: the engine closes with this scope.
                return await settle(small.exportPages(source, { pages: [0] }))
            }),
        )
        for (const error of limited) {
            expect(error).toMatchObject({
                code: 'LIMIT_EXCEEDED',
                message: `the PDF has ${source.length} bytes, the limit is 100 (maxAssetBytes)`,
            })
        }
        expect(
            await settle(
                engine.exportPages('file.pdf' as never, { pages: [0] }),
            ),
        ).toBeInstanceOf(TypeError)
    })

    test('stops with its signal and with the engine', async () => {
        const reason = new Error('the tab was closed')
        for (const backend of ['native', 'wasm'] as const) {
            // oxlint-disable-next-line no-await-in-loop -- one engine at a time
            const closing = await createEngine({ backend })
            const signal = AbortSignal.abort(reason)
            expect(
                // oxlint-disable-next-line no-await-in-loop
                await settle(
                    closing.exportPages(source, { pages: [0], signal }),
                ),
            ).toMatchObject({ code: 'ABORTED', cause: reason })
            // oxlint-disable-next-line no-await-in-loop
            await closing.close()
            expect(
                // oxlint-disable-next-line no-await-in-loop
                await settle(closing.exportPages(source, { pages: [0] })),
            ).toMatchObject({ code: 'ENGINE_CLOSED' })
        }
        const controller = new AbortController()
        const running = settle(
            engine.exportPages(source, {
                pages: [0],
                signal: controller.signal,
            }),
        )
        controller.abort(reason)
        expect(await running).toMatchObject({ code: 'ABORTED', cause: reason })
    })
})
