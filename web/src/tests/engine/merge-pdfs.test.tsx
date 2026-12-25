// Merging on both backends: they write the same bytes, keep the order of the
// files and refuse the same input. What happens to links, bookmarks, forms and
// layers is tested in `core/tests/page_export/merge.rs`.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    type MergeSource,
    mergePdfs,
    Page,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { fixture, pageCount, pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'

const backends = ['native', 'wasm'] as const
const engines: Engine[] = await Promise.all(
    backends.map((backend) => createEngine({ backend })),
)
const [engine] = engines as [Engine, Engine]

/** A document with pages of the given widths and a field called `city`. */
function source(title: string, widths: readonly number[]) {
    return engine.render(
        <Document
            title={title}
            formFields={[
                {
                    type: 'text',
                    name: 'city',
                    label: 'City',
                    page: 1,
                    rect: { x: 20, y: 20, width: 60, height: 20 },
                    value: title,
                },
            ]}
        >
            {widths.map((width) => (
                <Page key={width} size={{ width, height: 400 }}>
                    <Text>{title}</Text>
                </Page>
            ))}
        </Document>,
    )
}

const [cover, report] = await Promise.all([
    source('Cover', [200]),
    source('Report', [301, 302, 303]),
])

/** Width and rotation of every page, in page order. */
function pages(pdf: Uint8Array): string[] {
    return [
        ...pdfText(pdf).matchAll(
            /\/Type\/Page\/Parent[^/]*\/MediaBox\[0 0 (\d+)[^\]]*\](?:\/Rotate (\d+))?/g,
        ),
    ].map(([, width, rotation = '0']) => `${width} ${rotation}`)
}

/** The result of both backends, which must agree. */
async function merged(sources: readonly MergeSource[]): Promise<Uint8Array> {
    const [native, wasm] = await Promise.all(
        engines.map((each) => each.mergePdfs(sources)),
    )
    expect(Buffer.compare(native!, wasm!)).toBe(0)
    return native!
}

/** The cover between two pages of the report, which comes as two arrays. */
function around(first: Uint8Array, second: Uint8Array): MergeSource[] {
    return [{ pdf: first, pages: [0] }, cover, { pdf: second, pages: [1] }]
}

describe('mergePdfs', () => {
    test('joins whole files and selections in their order', async () => {
        const pdf = await merged([
            cover,
            { pdf: report, pages: [{ pageIndex: 2, rotate: 90 }, 0] },
            { pdf: cover },
        ])
        expect(pageCount(pdf)).toBe(4)
        expect(pages(pdf)).toEqual(['200 0', '303 90', '301 0', '200 0'])
        const text = pdfText(pdf)
        expect(text).toContain('/Title(Cover)')
        for (const name of ['city', 'city_2', 'city_3'])
            expect(text).toContain(`/T(${name})`)
    })

    test('one file is the export of all its pages', async () => {
        const exported = await engine.exportPages(report, {
            pages: [{ from: 0, to: 2 }],
        })
        expect(Buffer.compare(await merged([report]), exported)).toBe(0)
    })

    test('a file that appears again is the same document', async () => {
        const pdf = await merged(around(report, report))
        expect(pages(pdf)).toEqual(['301 0', '200 0', '302 0'])
        // Equal bytes count like the same array.
        const copied = await merged(around(report, report.slice()))
        expect(Buffer.compare(copied, pdf)).toBe(0)
    })

    test('the default engine reads array buffers and leaves them alone', async () => {
        const buffer = cover.slice().buffer
        const pdf = await mergePdfs([buffer, { pdf: report, pages: [1] }])
        expect(pages(pdf)).toEqual(['200 0', '302 0'])
        expect(Buffer.compare(new Uint8Array(buffer), cover)).toBe(0)
    })

    test('names the file that cannot be merged', async () => {
        const cases: [sources: unknown, code: string, path: string][] = [
            [[], 'INVALID_PAGE_SELECTION', 'sources'],
            ['a.pdf', 'INVALID_PAGE_SELECTION', 'sources'],
            [
                [cover, { pdf: report, pages: [] }],
                'INVALID_PAGE_SELECTION',
                'sources[1].pages',
            ],
            [
                [cover, { pdf: report, pages: [0, 3] }],
                'INVALID_PAGE_SELECTION',
                'sources[1].pages[1]',
            ],
            [
                [cover, { pdf: report, pages: [-1] }],
                'INVALID_PAGE_SELECTION',
                'sources[1].pages[0]',
            ],
            [
                [cover, cover, fixture('images/rgb.png')],
                'UNSUPPORTED_PDF',
                'sources[2]',
            ],
            [[cover.subarray(0, 40), cover], 'UNSUPPORTED_PDF', 'sources[0]'],
        ]
        for (const each of engines) {
            for (const [sources, code, path] of cases) {
                // eslint-disable-next-line no-await-in-loop -- one case at a time
                const error = await settle(
                    each.mergePdfs(sources as readonly MergeSource[]),
                )
                expect(error).toBeInstanceOf(RentnerPdfError)
                expect(error).toMatchObject({ code, path })
            }
        }
        expect(
            await settle(engine.mergePdfs([cover, 'report.pdf' as never])),
        ).toBeInstanceOf(TypeError)
    })

    test('the size limit applies to all files together', async () => {
        const limit = cover.length + report.length
        for (const backend of backends) {
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            await using small = await createEngine({
                backend,
                limits: { maxAssetBytes: limit },
            })
            // eslint-disable-next-line no-await-in-loop
            expect(pageCount(await small.mergePdfs([cover, report]))).toBe(4)
            expect(
                // eslint-disable-next-line no-await-in-loop
                await settle(small.mergePdfs([cover, report, cover.slice()])),
            ).toMatchObject({ code: 'LIMIT_EXCEEDED' })
        }
    })

    test('stops with its signal and with the engine', async () => {
        const reason = new Error('the tab was closed')
        for (const backend of backends) {
            // eslint-disable-next-line no-await-in-loop -- one engine at a time
            const closing = await createEngine({ backend })
            const signal = AbortSignal.abort(reason)
            expect(
                // eslint-disable-next-line no-await-in-loop
                await settle(closing.mergePdfs([cover], { signal })),
            ).toMatchObject({ code: 'ABORTED', cause: reason })
            // eslint-disable-next-line no-await-in-loop
            await closing.close()
            expect(
                // eslint-disable-next-line no-await-in-loop
                await settle(closing.mergePdfs([cover])),
            ).toMatchObject({ code: 'ENGINE_CLOSED' })
        }
    })
})
