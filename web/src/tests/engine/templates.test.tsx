import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    Document,
    Keep,
    Page,
    PageNumber,
    RentnerPdfError,
    Text,
    TotalPages,
    View,
} from '../../index.ts'
import { notoSans, pageCount, pdfText } from '../fixtures.ts'

const lineOf = (marker: string): number =>
    readFileSync(import.meta.path, 'utf8')
        .split(/\r?\n/)
        .findIndex((line) => line.includes(marker)) + 1

const lines = (count: number): string =>
    Array.from({ length: count }, (_, index) => `Line ${index + 1}`).join('\n')

describe('page templates in the engine', () => {
    test('footers with page x of y render on every page', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const result = await engine.renderDetailed(
            <Document>
                <Page
                    size={{ width: 200, height: 120 }}
                    footer={
                        <Text>
                            Page <PageNumber /> of <TotalPages />
                        </Text>
                    }
                >
                    <Text>{lines(12)}</Text>
                </Page>
            </Document>,
        )
        expect(result.pageCount).toBe(3)
        expect(pageCount(result.pdf)).toBe(3)
        // Without `numbering` the viewer's own page numbers are right.
        expect(pdfText(result.pdf)).not.toContain('/PageLabels')
    })

    test('numbering writes page labels', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const pdf = await engine.render(
            <Document>
                <Page numbering={{ format: 'lower-roman' }}>
                    <Text>Preface</Text>
                </Page>
                <Page numbering={{ start: 1 }}>
                    <Text>Chapter 1</Text>
                </Page>
            </Document>,
        )
        const text = pdfText(pdf)
        expect(text).toContain('/PageLabels')
        expect(text).toContain('/S/r')
        expect(text).toContain('/S/D')
    })

    test('a header that leaves no room fails at the header', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const error = await engine
            .render(
                <Document>
                    <Page
                        size={{ width: 200, height: 60 }}
                        header={<Text>{lines(4)}</Text>} // marker: tall header
                    />
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].header',
        })
        expect(error).toHaveProperty(
            'source.lineNumber',
            lineOf('marker: tall header'),
        )
    })

    test('markers in headers are rejected', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const error = await engine
            .render(
                <Document>
                    <Page header={<Text marker="chapter">Title</Text>} />
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            path: 'pages[0].header.markers',
        })
    })
})

describe('wrap diagnostics', () => {
    test('renderDetailed says why a block moved, with its JSX source', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const result = await engine.renderDetailed(
            <Document>
                <Page size={{ width: 200, height: 120 }}>
                    <Text>{lines(4)}</Text>
                    <Keep>
                        <Text>{lines(3)}</Text>
                    </Keep>
                    <View className="h-[200pt]" />
                </Page>
            </Document>,
        )
        expect(result.diagnostics).toEqual([
            {
                pageIndex: 0,
                path: 'pages[0].children[1]',
                reason: 'KEEP_TOGETHER',
                message:
                    'moved to the next page to stay on one page (break-inside-avoid)',
                source: expect.objectContaining({
                    lineNumber: lineOf('<Keep>'),
                }),
            },
            {
                pageIndex: 1,
                path: 'pages[0].children[2]',
                reason: 'DOES_NOT_FIT',
                message: expect.stringContaining('does not fit'),
                source: expect.objectContaining({
                    lineNumber: lineOf('h-[200pt]'),
                }),
            },
            {
                pageIndex: 2,
                path: 'pages[0].children[2]',
                reason: 'FORCED_OVERSIZE',
                message: expect.stringContaining('taller than'),
                source: expect.objectContaining({
                    lineNumber: lineOf('h-[200pt]'),
                }),
            },
        ])
    })

    test('documents that fit have no diagnostics', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const result = await engine.renderDetailed({
            pages: [{ children: [{ t: 'text', text: 'Hello' }] }],
        })
        expect(result.diagnostics).toEqual([])
    })
})
