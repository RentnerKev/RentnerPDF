// Tagged PDF and PDF/UA-1 through the TypeScript API: the props become IR
// fields, the engine writes a structure tree, and missing alt text is a
// warning, a strict-mode error or a standard violation.
import { describe, expect, test } from 'bun:test'
import { createElement as createReactElement } from 'react'
import {
    Cell,
    cell,
    createEngine,
    Document,
    document,
    Image,
    image,
    Page,
    page,
    RentnerPdfError,
    renderToIrSync,
    Row,
    row,
    Svg,
    svg,
    Table,
    table,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import * as react from '../../react.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'

const logo = fixture('images/rgb.png')
const chart = fixture('images/chart.svg')

function Report() {
    return (
        <Document title="Report" lang="en" standard="pdf-ua-1">
            <Page>
                <Text role="h1">Summary</Text>
                <View role="figure" alt="Revenue chart">
                    <Svg src={chart} className="w-32" />
                </View>
                <Image src={logo} alt="" className="w-8" />
                <Table>
                    <Row header>
                        <Cell>Region</Cell>
                        <Cell>Revenue</Cell>
                    </Row>
                    <Row>
                        <Cell role="th" scope="row">
                            North
                        </Cell>
                        <Cell value={1200} />
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

/** A document with an image without alt text. */
function Untold({ tagged, ua }: { tagged?: boolean; ua?: boolean }) {
    return (
        <Document
            title="T"
            lang="en"
            tagged={tagged}
            {...(ua === true ? { standard: 'pdf-ua-1' as const } : {})}
        >
            <Page>
                <Image src={logo} className="w-8" />
            </Page>
        </Document>
    )
}

describe('tagged PDF', () => {
    test('JSX and factories build the same IR', () => {
        const factories = document(
            { title: 'Report', lang: 'en', standard: 'pdf-ua-1' },
            [
                page({}, [
                    text({ role: 'h1' }, 'Summary'),
                    view({ role: 'figure', alt: 'Revenue chart' }, [
                        svg({ src: chart, className: 'w-32' }),
                    ]),
                    image({ src: logo, alt: '', className: 'w-8' }),
                    table({}, [
                        row({ header: true }, [
                            cell({}, 'Region'),
                            cell({}, 'Revenue'),
                        ]),
                        row({}, [
                            cell({ role: 'th', scope: 'row' }, 'North'),
                            cell({ value: 1200 }),
                        ]),
                    ]),
                ]),
            ],
        )
        const ir = renderToIrSync(<Report />)
        expect(ir).toEqual(factories)
        expect(ir.standards).toEqual(['pdf-ua-1'])
        expect(ir.pages[0]?.children?.[1]).toMatchObject({
            role: 'figure',
            alt: 'Revenue chart',
        })
        expect(
            document({ tagged: true, standard: ['pdf-ua-1'] }, []),
        ).toMatchObject({ tagged: true, standards: ['pdf-ua-1'] })
    })

    test('renders a PDF/UA-1 document with its structure tree', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const result = await engine.renderDetailed(<Report />)
        expect(result.warnings).toEqual([])
        const pdf = pdfText(result.pdf)
        expect(pdf).toContain('/StructTreeRoot')
        expect(pdf).toContain('/S/H1')
        expect(pdf).toContain('/S/Figure/P')
        expect(pdf).toContain('/Alt(Revenue chart)')
        expect(pdf).toContain('/Scope/Row')
        expect(pdf).toContain('/Scope/Column')
        expect(pdf).toContain('/DisplayDocTitle true')
        expect(pdf).toContain('pdfuaid:part>1<')
    })

    test('untagged documents have no structure tree', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const pdf = pdfText(
            await engine.render(
                <Document>
                    <Page>
                        <Text role="h1">Summary</Text>
                    </Page>
                </Document>,
            ),
        )
        expect(pdf).not.toContain('/StructTreeRoot')
    })

    test('missing alt text warns, fails in strict mode and violates PDF/UA-1', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const warned = await engine.renderDetailed(<Untold tagged />)
        expect(warned.warnings).toEqual([
            expect.objectContaining({
                code: 'MISSING_ALT_TEXT',
                path: 'pages[0].children[0]',
            }),
        ])
        expect(warned.warnings[0]?.source?.fileName).toContain(
            'tagging.test.tsx',
        )
        const untagged = await engine.renderDetailed(<Untold />)
        expect(untagged.warnings).toEqual([])

        const strict = await createEngine({ fonts: [notoSans], strict: true })
        const strictError = await strict
            .render(<Untold tagged />)
            .catch((caught: unknown) => caught)
        expect(strictError).toBeInstanceOf(RentnerPdfError)
        expect(strictError).toMatchObject({
            code: 'INVALID_DOCUMENT',
            warning: 'MISSING_ALT_TEXT',
            path: 'pages[0].children[0]',
        })

        const uaError = await engine
            .render(<Untold ua />)
            .catch((caught: unknown) => caught)
        expect(uaError).toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'pages[0].children[0]',
        })
    })

    test('unknown roles warn in tagged documents', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const result = await engine.renderDetailed(
            document({ tagged: true }, [
                page({}, [{ t: 'text', text: 'Hi', role: 'heading' }]),
            ]),
        )
        expect(result.warnings).toEqual([
            expect.objectContaining({
                code: 'UNKNOWN_ROLE',
                path: 'pages[0].children[0].role',
            }),
        ])
    })

    test('the React path renders the same tagged PDF', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const own = await engine.render(<Report />)
        const viaReact = await react.renderToPdf(
            createReactElement(
                react.Document,
                { title: 'Report', lang: 'en', standard: 'pdf-ua-1' },
                createReactElement(
                    react.Page,
                    null,
                    createReactElement(react.Text, { role: 'h1' }, 'Summary'),
                    createReactElement(
                        react.View,
                        { role: 'figure', alt: 'Revenue chart' },
                        createReactElement(react.Svg, {
                            src: chart,
                            className: 'w-32',
                        }),
                    ),
                    createReactElement(react.Image, {
                        src: logo,
                        alt: '',
                        className: 'w-8',
                    }),
                    createReactElement(
                        react.Table,
                        null,
                        createReactElement(
                            react.Row,
                            { header: true },
                            createReactElement(react.Cell, null, 'Region'),
                            createReactElement(react.Cell, null, 'Revenue'),
                        ),
                        createReactElement(
                            react.Row,
                            null,
                            createReactElement(
                                react.Cell,
                                { role: 'th', scope: 'row' },
                                'North',
                            ),
                            createReactElement(react.Cell, { value: 1200 }),
                        ),
                    ),
                ),
            ),
            { engine },
        )
        expect(Buffer.compare(viaReact, own)).toBe(0)
    })
})
