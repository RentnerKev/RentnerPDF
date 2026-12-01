import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    Anchor,
    anchor,
    createEngine,
    Document,
    document,
    Link,
    link,
    Page,
    page,
    RentnerPdfError,
    renderToIrSync,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import { notoSans, pdfText } from '../fixtures.ts'

const created = new Date(Date.UTC(2026, 11, 1, 8, 30))

const lineOf = (marker: string): number =>
    readFileSync(import.meta.path, 'utf8')
        .split(/\r?\n/)
        .findIndex((line) => line.includes(marker)) + 1

const Report = () => (
    <Document title="Report" creator="Billing 4.2" creationDate={created}>
        <Page>
            <Text role="h1">Summary</Text>
            <Link href="https://example.com/report" className="text-blue-700">
                <Text>Online version</Text>
            </Link>
            <Link href="#terms">
                <Text>Terms</Text>
            </Link>
            <Text role="h2" bookmark={false}>
                Draft
            </Text>
            <View bookmark="Details" className="h-4" />
        </Page>
        <Page>
            <Anchor id="terms" bookmark={{ title: 'Terms', level: 1 }} />
            <Text id="clause-1">Clause 1</Text>
        </Page>
    </Document>
)

describe('links, anchors and the outline', () => {
    test('JSX and factories build the same IR', () => {
        const factories = document(
            { title: 'Report', creator: 'Billing 4.2', creationDate: created },
            [
                page({}, [
                    text({ role: 'h1' }, 'Summary'),
                    link(
                        {
                            href: 'https://example.com/report',
                            className: 'text-blue-700',
                        },
                        [text('Online version')],
                    ),
                    link({ href: '#terms' }, [text('Terms')]),
                    text({ role: 'h2', bookmark: false }, 'Draft'),
                    view({ bookmark: 'Details', className: 'h-4' }),
                ]),
                page({}, [
                    anchor({
                        id: 'terms',
                        bookmark: { title: 'Terms', level: 1 },
                    }),
                    text({ id: 'clause-1' }, 'Clause 1'),
                ]),
            ],
        )
        const ir = renderToIrSync(<Report />)
        expect(ir).toEqual(factories)
        expect(ir.meta?.creationDate).toBe('2026-12-01T08:30:00.000Z')
        expect(ir.pages[0]?.children?.[3]).toEqual({
            t: 'text',
            text: 'Draft',
            role: 'h2',
            bookmark: { level: 0 },
        })
        expect(ir.pages[0]?.children?.[4]).toMatchObject({
            bookmark: { title: 'Details' },
        })
    })

    test('render to link annotations, named destinations and bookmarks', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const pdf = pdfText(await engine.render(<Report />))
        expect(pdf).toContain('/URI(https://example.com/report)')
        expect(pdf).toContain('/Dest(terms)')
        expect(pdf).toContain('/Names[(clause-1)')
        expect(pdf.match(/\/Subtype\/Link/g)).toHaveLength(2)
        expect(pdf).toContain('/Type/Outlines')
        expect(pdf).toContain('/Title(Summary)')
        expect(pdf).toContain('/Title(Details)')
        expect(pdf).toContain('/Title(Terms)')
        expect(pdf).not.toContain('/Title(Draft)')
        expect(pdf).toContain('/Creator(Billing 4.2)')
        expect(pdf).toContain('/CreationDate(D:20261201083000Z)')
    })

    test('a link to a missing anchor fails with the path and JSX source', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const error = await engine
            .render(
                <Document>
                    <Page>
                        {/* marker: broken link (the next line) */}
                        <Link href="#nowhere">
                            <Text>Go</Text>
                        </Link>
                    </Page>
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].children[0].href',
        })
        expect(error).toHaveProperty(
            'source.lineNumber',
            lineOf('marker: broken link') + 1,
        )
    })

    test('an invalid creation date fails in the engine', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const errors = await Promise.all(
            [new Date(Number.NaN), '01.12.2026'].map((creationDate) =>
                engine
                    .render(document({ creationDate }, [page()]))
                    .catch((caught: unknown) => caught),
            ),
        )
        for (const error of errors) {
            expect(error).toMatchObject({
                code: 'INVALID_DOCUMENT',
                path: 'meta.creationDate',
            })
        }
    })
})
