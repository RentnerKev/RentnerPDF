/** @jsxImportSource react */
// The markup the React components render (D-09): explicit prop
// serialization, slots for element props, and the per-render registry for
// bytes and table data. The engine side is tested in render.test.tsx.
import { describe, expect, test } from 'bun:test'
import { Suspense, use } from 'react'
import { renderToString } from 'react-dom/server'
import type { TableColumn } from '../../index.ts'
import {
    Anchor,
    Cell,
    Document,
    Footer,
    Header,
    Image,
    Keep,
    Link,
    Marker,
    Page,
    PageBreak,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '../../react.ts'
import { renderToMarkup } from '../../react/render.ts'

const logo = new Uint8Array([0x89, 0x50, 0x4e, 0x47])
const stationery = new Uint8Array([0x25, 0x50, 0x44, 0x46])

/** The markup of a render without React's development-only `debug` ids. */
async function markupOf(element: React.ReactNode): Promise<string> {
    const { markup } = await renderToMarkup(element)
    return new TextDecoder().decode(markup).replaceAll(/ debug="\d+"/g, '')
}

/** The markup of one page's content. */
async function pageMarkup(content: React.ReactNode): Promise<string> {
    const markup = await markupOf(
        <Document>
            <Page>{content}</Page>
        </Document>,
    )
    return markup.slice(
        '<rpdf-document><rpdf-page>'.length,
        -'</rpdf-page></rpdf-document>'.length,
    )
}

function InlineLink() {
    return (
        <Link src="#terms" style={{ textDecoration: 'underline' }}>
            <Text role="em" lang="de">
                Bedingungen
            </Text>
        </Link>
    )
}

function ReportHeader() {
    return (
        <Header className="border-b" data-part="header">
            <Text>Report</Text>
        </Header>
    )
}

describe('React components', () => {
    test('document metadata becomes attributes, dates in UTC', async () => {
        expect(
            await markupOf(
                <Document
                    title="Invoice"
                    author="A"
                    subject="S"
                    keywords={['a', 'b']}
                    lang="de-DE"
                    creator="Billing 4.2"
                    creationDate={new Date(Date.UTC(2026, 11, 1, 9, 30))}
                />,
            ),
        ).toBe(
            '<rpdf-document title="Invoice" author="A" subject="S" keywords="[&quot;a&quot;,&quot;b&quot;]" lang="de-DE" creator="Billing 4.2" creation-date="2026-12-01T09:30:00.000Z"></rpdf-document>',
        )
    })

    test('document hyphenation is serialized as a root markup attribute', async () => {
        expect(
            await markupOf(
                <Document
                    hyphenation={{
                        minWord: 0,
                        minAfter: 3,
                        exceptions: ['off\u00adice'],
                    }}
                />,
            ),
        ).toBe(
            '<rpdf-document hyphenation="{&quot;minWord&quot;:0,&quot;minAfter&quot;:3,&quot;exceptions&quot;:[&quot;off\u00adice&quot;]}"></rpdf-document>',
        )
    })

    test('tagged PDF props: standards, tagged, figure alt and header scope', async () => {
        expect(
            await markupOf(
                <Document title="Report" lang="en" standard="pdf-ua-1" tagged>
                    <Page>
                        <View role="figure" alt="Chart" />
                        <Table>
                            <Row header>
                                <Cell role="th" scope="col">
                                    Item
                                </Cell>
                            </Row>
                        </Table>
                    </Page>
                </Document>,
            ),
        ).toBe(
            '<rpdf-document title="Report" lang="en" standards="[&quot;pdf-ua-1&quot;]" tagged=""><rpdf-page><rpdf-view role="figure" alt="Chart"></rpdf-view><rpdf-table><rpdf-row header=""><rpdf-cell role="th" scope="col">Item</rpdf-cell></rpdf-row></rpdf-table></rpdf-page></rpdf-document>',
        )
    })

    test('className and typed style: class and style-json, numbers stay points', async () => {
        expect(
            await pageMarkup(
                <View
                    className="flex gap-4"
                    style={{ paddingTop: 10, color: 'oklch(0.5 0.1 200)' }}
                    role="section"
                    lang="en"
                    id="items"
                    bookmark={{ title: 'Items', level: 2 }}
                    marker={[{ name: 'customer', value: 'ACME' }]}
                />,
            ),
        ).toBe(
            '<rpdf-view class="flex gap-4" style-json="{&quot;paddingTop&quot;:10,&quot;color&quot;:&quot;oklch(0.5 0.1 200)&quot;}" role="section" lang="en" id="items" bookmark="{&quot;title&quot;:&quot;Items&quot;,&quot;level&quot;:2}" markers="[{&quot;name&quot;:&quot;customer&quot;,&quot;value&quot;:&quot;ACME&quot;}]"></rpdf-view>',
        )
    })

    test('text children stay text; placeholders are elements', async () => {
        expect(
            await pageMarkup(
                <Text role="h1" marker="chapter" bookmark={false}>
                    No. {42} {'a & <b> "c"'} <PageNumber format="lower-roman" />{' '}
                    <TotalPages scope="section" />
                    <Marker name="chapter" select="last" />
                </Text>,
            ),
        ).toBe(
            '<rpdf-text role="h1" bookmark="false" markers="[{&quot;name&quot;:&quot;chapter&quot;}]">No. <!-- -->42<!-- --> <!-- -->a &amp; &lt;b&gt; &quot;c&quot;<!-- --> <rpdf-page-number format="lower-roman"></rpdf-page-number> <rpdf-total-pages scope="section"></rpdf-total-pages><rpdf-marker name="chapter" select="last"></rpdf-marker></rpdf-text>',
        )
    })

    test('nested React Text and Link render as inline runs', async () => {
        expect(
            await pageMarkup(
                <Text>
                    {'Read '}
                    <Text role="strong" className="font-bold">
                        <InlineLink />
                        {' on page '}
                        <PageNumber />
                    </Text>
                    .
                </Text>,
            ),
        ).toBe(
            '<rpdf-text>Read <rpdf-span class="font-bold" role="strong"><rpdf-span style-json="{&quot;textDecoration&quot;:&quot;underline&quot;}" href="#terms"><rpdf-span role="em" lang="de">Bedingungen</rpdf-span></rpdf-span> on page <rpdf-page-number></rpdf-page-number></rpdf-span>.</rpdf-text>',
        )
    })

    test('a React inline link rejects block-only properties', async () => {
        await expect(
            pageMarkup(
                <Text>
                    <Link src="#terms" id="inline">
                        Read
                    </Link>
                </Text>,
            ),
        ).rejects.toThrow('<Link> does not accept `id` inside <Text>')
    })

    test('links, anchors, page breaks and keep groups are views', async () => {
        expect(
            await pageMarkup(
                <>
                    <Link href="#terms" className="underline">
                        <Text>Terms</Text>
                    </Link>
                    <Anchor id="terms" bookmark="Terms" />
                    <PageBreak />
                    <Keep withNext className="mt-4">
                        <Text>Kept</Text>
                    </Keep>
                </>,
            ),
        ).toBe(
            [
                '<rpdf-view class="underline" href="#terms"><rpdf-text>Terms</rpdf-text></rpdf-view>',
                '<rpdf-view id="terms" bookmark="{&quot;title&quot;:&quot;Terms&quot;}"></rpdf-view>',
                '<rpdf-view class="break-after-page"></rpdf-view>',
                '<rpdf-view class="break-inside-avoid break-after-avoid mt-4"><rpdf-text>Kept</rpdf-text></rpdf-view>',
            ].join(''),
        )
    })

    test('data attributes and datasets become one attribute', async () => {
        const markup = await pageMarkup(
            <View id="lines" dataset={{ group: 'a' }} data-line-id={2}>
                <Text data-field="note">A</Text>
            </View>,
        )
        const decoded = markup.replaceAll('&quot;', '"')
        expect(decoded).toContain('{"group":"a","lineId":"2"}')
        expect(decoded).toContain('{"field":"note"}')
        expect(decoded).not.toContain('data-')
    })

    test('booleans are "" and "false", numbers decimal, objects JSON', async () => {
        expect(
            await pageMarkup(
                <Table
                    columns={[{ width: '1fr' }, { width: 80, align: 'right' }]}
                    cellClassName="px-2"
                    repeatHeader={false}
                    repeatFooter
                    runningTotals={{
                        carryForwardLabel: 'Carried forward',
                        broughtForwardLabel: 'Brought forward',
                    }}
                >
                    <Row header className="font-bold">
                        <Cell colSpan={2} rowSpan={1} value={-12_345}>
                            Total
                        </Cell>
                    </Row>
                </Table>,
            ),
        ).toBe(
            '<rpdf-table columns="[{&quot;width&quot;:&quot;1fr&quot;},{&quot;width&quot;:80,&quot;align&quot;:&quot;right&quot;}]" cell-class-name="px-2" repeat-header="false" repeat-footer="" running-totals="{&quot;carryForwardLabel&quot;:&quot;Carried forward&quot;,&quot;broughtForwardLabel&quot;:&quot;Brought forward&quot;}"><rpdf-row header="" class="font-bold"><rpdf-cell col-span="2" row-span="1" value="-12345">Total</rpdf-cell></rpdf-row></rpdf-table>',
        )
    })

    test('header, footer and variants render as slots', async () => {
        const markup = await markupOf(
            <Document>
                <Page
                    size={{ width: 300, height: 400 }}
                    orientation="landscape"
                    numbering={{ start: 3, format: 'lower-roman' }}
                    header={<Text>Report</Text>}
                    footer={
                        <>
                            <Text>a</Text>
                            <Text>b</Text>
                        </>
                    }
                    first={{ header: null, letterhead: { src: stationery } }}
                    last={{ footer: <Text>Thanks</Text>, letterhead: null }}
                    odd={{}}
                >
                    <Text>Body</Text>
                </Page>
            </Document>,
        )
        expect(markup).toBe(
            [
                '<rpdf-document><rpdf-page size="{&quot;width&quot;:300,&quot;height&quot;:400}" orientation="landscape" numbering="{&quot;start&quot;:3,&quot;format&quot;:&quot;lower-roman&quot;}" first="{&quot;letterhead&quot;:{&quot;asset&quot;:0}}" odd="{}" last="{&quot;letterhead&quot;:null}">',
                '<rpdf-slot name="header"><rpdf-text>Report</rpdf-text></rpdf-slot>',
                '<rpdf-slot name="footer"><rpdf-text>a</rpdf-text><rpdf-text>b</rpdf-text></rpdf-slot>',
                '<rpdf-slot name="first.header"></rpdf-slot>',
                '<rpdf-slot name="last.footer"><rpdf-text>Thanks</rpdf-text></rpdf-slot>',
                '<rpdf-text>Body</rpdf-text></rpdf-page></rpdf-document>',
            ].join(''),
        )
    })

    test('Header and Footer render as slots with a view', async () => {
        expect(
            await pageMarkup(
                <>
                    <ReportHeader />
                    <Text>Body</Text>
                    <Header on="first" className="border-b" />
                    <Footer on="last" marker={{ name: 'end', value: 'yes' }}>
                        <Text>Thanks</Text>
                    </Footer>
                </>,
            ),
        ).toBe(
            [
                '<rpdf-slot name="header"><rpdf-view class="border-b" dataset="{&quot;part&quot;:&quot;header&quot;}"><rpdf-text>Report</rpdf-text></rpdf-view></rpdf-slot>',
                '<rpdf-text>Body</rpdf-text>',
                '<rpdf-slot name="first.header"></rpdf-slot>',
                '<rpdf-slot name="last.footer"><rpdf-view markers="[{&quot;name&quot;:&quot;end&quot;,&quot;value&quot;:&quot;yes&quot;}]"><rpdf-text>Thanks</rpdf-text></rpdf-view></rpdf-slot>',
            ].join(''),
        )
    })

    test('bytes go to the registry once per buffer or SVG string', async () => {
        const chart =
            '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>'
        const rendered = await renderToMarkup(
            <Document>
                <Page letterhead={{ src: stationery, page: 1 }}>
                    <Image src={logo} alt="Logo" className="w-32" />
                    <Image src={logo} />
                    <Svg src={chart} />
                    <Svg src={chart} role="artifact" />
                </Page>
            </Document>,
        )
        const markup = new TextDecoder()
            .decode(rendered.markup)
            .replaceAll(/ debug="\d+"/g, '')
        expect(markup).toBe(
            '<rpdf-document><rpdf-page letterhead="{&quot;asset&quot;:0,&quot;page&quot;:1}"><rpdf-image alt="Logo" class="w-32" asset="1"></rpdf-image><rpdf-image asset="1"></rpdf-image><rpdf-svg asset="2"></rpdf-svg><rpdf-svg role="artifact" asset="2"></rpdf-svg></rpdf-page></rpdf-document>',
        )
        expect(rendered.assets).toHaveLength(3)
        expect(rendered.assets[1]).toBe(logo)
        expect(new TextDecoder().decode(rendered.assets[2])).toBe(chart)
        expect(rendered.channel).toBeUndefined()
    })

    test('data tables keep their rows out of the markup', async () => {
        interface Item {
            readonly name: string
            readonly cents: number | null
        }
        const items: Item[] = Array.from({ length: 1000 }, (_, index) => ({
            name: `Item ${index}`,
            cents: index === 3 ? null : index * 100,
        }))
        const columns = [
            { key: 'name', header: 'Item', width: '1fr' },
            {
                key: 'cents',
                header: 'Amount',
                align: 'right',
                sum: true,
                format: { minorUnits: 2, decimal: ',', suffix: ' €' },
            },
        ] satisfies TableColumn<Item>[]
        const rendered = await renderToMarkup(
            <Document>
                <Page>
                    <Table
                        data={items}
                        columns={columns}
                        rowClassName="odd:bg-gray-50"
                        totals={{ label: 'Total' }}
                    />
                    <Table data={items} columns={columns} />
                </Page>
            </Document>,
        )
        const markup = new TextDecoder()
            .decode(rendered.markup)
            .replaceAll(/ debug="\d+"/g, '')
        const columnsJson =
            '[{&quot;key&quot;:&quot;name&quot;,&quot;header&quot;:&quot;Item&quot;,&quot;width&quot;:&quot;1fr&quot;,&quot;text&quot;:{&quot;at&quot;:0,&quot;len&quot;:1000}},{&quot;key&quot;:&quot;cents&quot;,&quot;header&quot;:&quot;Amount&quot;,&quot;align&quot;:&quot;right&quot;,&quot;sum&quot;:true,&quot;format&quot;:{&quot;minorUnits&quot;:2,&quot;decimal&quot;:&quot;,&quot;,&quot;suffix&quot;:&quot; €&quot;},&quot;values&quot;:{&quot;at&quot;:0,&quot;len&quot;:1000}}]'
        expect(markup).toBe(
            `<rpdf-document><rpdf-page><rpdf-table row-class-name="odd:bg-gray-50" totals="{&quot;label&quot;:&quot;Total&quot;}" rows="1000" columns="${columnsJson}"></rpdf-table><rpdf-table rows="1000" columns="${columnsJson}"></rpdf-table></rpdf-page></rpdf-document>`,
        )
        // The same rows array and columns are written to the channel once.
        expect(rendered.channel).toEqual({ text: 0, ends: 1, values: 2 })
        expect(rendered.assets[1]?.byteLength).toBe(1000 * 4)
        expect(rendered.assets[2]?.byteLength).toBe(1000 * 8)
        expect(rendered.markup.byteLength).toBeLessThan(2048)
    })

    test('element rows and custom cells of data tables', async () => {
        interface Item {
            readonly name: string
            readonly cents: number
        }
        const items: Item[] = [
            { name: 'A', cents: 100 },
            { name: 'B', cents: -5 },
        ]
        const markup = await pageMarkup(
            <Table
                data={items}
                columns={[
                    {
                        key: 'name',
                        // A plain cell for nothing; rows inside a custom
                        // cell keep their row cells.
                        cell: (item) =>
                            item.cents < 0 ? (
                                <Cell className="text-red-700">
                                    <Table>
                                        <Row>
                                            <Cell>{item.name}</Cell>
                                        </Row>
                                    </Table>
                                </Cell>
                            ) : null,
                    },
                    { key: 'cents', sum: true },
                ]}
                splitRows
                marker={{ name: 'section', value: 'Items' }}
            >
                <Row before={1}>
                    <Cell colSpan={2}>Sub</Cell>
                </Row>
            </Table>,
        )
        expect(markup).toStartWith(
            '<rpdf-table split-rows="" markers="[{&quot;name&quot;:&quot;section&quot;,&quot;value&quot;:&quot;Items&quot;}]" rows="2" columns="',
        )
        expect(markup).toEndWith(
            '<rpdf-row before="1"><rpdf-cell col-span="2">Sub</rpdf-cell></rpdf-row><rpdf-cell column="0"></rpdf-cell><rpdf-cell class="text-red-700" column="0"><rpdf-table><rpdf-row><rpdf-cell>B</rpdf-cell></rpdf-row></rpdf-table></rpdf-cell></rpdf-table>',
        )
        // The renderers stay out of the columns.
        expect(markup).not.toContain('cell&quot;')
    })

    test('markers on images and mirrored margins are attributes', async () => {
        const markup = await markupOf(
            <Document>
                <Page mirrorMargins>
                    <Image
                        src={logo}
                        marker={{ name: 'section', value: 'Logo' }}
                    />
                </Page>
            </Document>,
        )
        expect(markup).toBe(
            '<rpdf-document><rpdf-page mirror-margins=""><rpdf-image markers="[{&quot;name&quot;:&quot;section&quot;,&quot;value&quot;:&quot;Logo&quot;}]" asset="0"></rpdf-image></rpdf-page></rpdf-document>',
        )
    })

    test('components without children reject them', async () => {
        await expect(
            renderToMarkup(
                <Document>
                    <Page>
                        {/* @ts-expect-error This verifies the runtime error for an invalid child. */}
                        <Image src={logo}>
                            <Text>caption</Text>
                        </Image>
                    </Page>
                </Document>,
            ),
        ).rejects.toThrow('<Image> has no children; found <Text>')
    })

    test('a markup deadline aborts a pending Suspense boundary', async () => {
        const pending = new Promise<string>(() => undefined)
        function Waiting() {
            return <Text>{use(pending)}</Text>
        }

        await expect(
            renderToMarkup(
                <Document>
                    <Page>
                        <Suspense fallback={<Text>Loading…</Text>}>
                            <Waiting />
                        </Suspense>
                    </Page>
                </Document>,
                { timeoutMs: 1 },
            ),
        ).rejects.toMatchObject({
            code: 'ABORTED',
            message: 'the React render did not finish within 1 ms (timeoutMs)',
        })
    })

    test('src must be bytes', async () => {
        const error = await renderToMarkup(
            <Document>
                <Page>
                    <Image src={'logo.png' as unknown as Uint8Array} />
                </Page>
            </Document>,
        ).catch((caught: unknown) => caught)
        expect(error).toMatchObject({
            name: 'RentnerPdfError',
            code: 'INVALID_DOCUMENT',
            message: expect.stringContaining(
                'image src must be the image bytes',
            ),
        })
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('Image'),
        )
    })

    test('a data table with a Date fails with the row and key', async () => {
        const error = await renderToMarkup(
            <Document>
                <Page>
                    <Table
                        data={[{ when: new Date(0) as unknown as string }]}
                        columns={[{ key: 'when' }]}
                    />
                </Page>
            </Document>,
        ).catch((caught: unknown) => caught)
        expect(error).toMatchObject({
            name: 'RentnerPdfError',
            code: 'INVALID_DOCUMENT',
            path: 'Table.data[0].when',
        })
        expect(error).toHaveProperty(
            'componentStack',
            expect.stringContaining('Table'),
        )
    })

    test('outside renderToPdf the components explain themselves', () => {
        expect(() => renderToString(<View />)).toThrow(
            '<View> from @rentnerkev/pdf/react renders only inside renderToPdf()',
        )
    })
})
