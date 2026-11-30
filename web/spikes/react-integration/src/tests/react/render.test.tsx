import { afterEach, beforeEach, expect, test } from 'bun:test'
import type { ReactNode } from 'react'
import {
    Cell,
    Document,
    Image,
    Page,
    PageNumber,
    renderToMarkup,
    resolveStreamMode,
    Row,
    Table,
    Text,
    View,
} from '../../react/index.ts'
import { invoiceData } from '../../scenarios/data.ts'
import { Invoice } from '../../scenarios/react/documents.tsx'

const decoder = new TextDecoder()
let consoleErrors: string[] = []
const originalError = console.error

beforeEach(() => {
    consoleErrors = []
    console.error = (...args: unknown[]) => {
        consoleErrors.push(args.map(String).join(' '))
    }
})

afterEach(() => {
    console.error = originalError
})

async function markupOf(element: ReactNode): Promise<string> {
    return decoder.decode((await renderToMarkup(element)).markup)
}

test('serializes props explicitly into the custom-element dialect', async () => {
    const html = await markupOf(
        <Document title={'Q "1" & <2>'}>
            <Page
                size="A4"
                className="p-8"
                footer={
                    <Text>
                        Page <PageNumber />
                    </Text>
                }
            >
                <View
                    className="flex"
                    style={{
                        fontSize: 12,
                        lineHeight: 1.4,
                        '--brand': '#0f766e',
                    }}
                >
                    <Image src={new Uint8Array(4)} alt="Logo" />
                </View>
                <Table columns={[{ key: 'a', header: 'A' }]} repeatHeader>
                    <Row header>
                        <Cell colSpan={1}>A</Cell>
                    </Row>
                </Table>
            </Page>
        </Document>,
    )
    expect(html).toBe(
        '<rpdf-document title="Q &quot;1&quot; &amp; &lt;2&gt;">' +
            '<rpdf-page size="A4" class="p-8">' +
            '<rpdf-slot name="footer"><rpdf-text>Page <rpdf-page-number></rpdf-page-number></rpdf-text></rpdf-slot>' +
            '<rpdf-view class="flex" style="font-size:12px;line-height:1.4;--brand:#0f766e">' +
            '<rpdf-image asset="0" alt="Logo"></rpdf-image></rpdf-view>' +
            '<rpdf-table columns="[{&quot;key&quot;:&quot;a&quot;,&quot;header&quot;:&quot;A&quot;}]" repeat-header="">' +
            '<rpdf-row header=""><rpdf-cell colspan="1">A</rpdf-cell></rpdf-row></rpdf-table>' +
            '</rpdf-page></rpdf-document>',
    )
})

test('renders the S2 invoice in development mode without React warnings', async () => {
    const html = await markupOf(<Invoice data={invoiceData()} />)
    expect(html.startsWith('<rpdf-document')).toBe(true)
    expect(consoleErrors).toEqual([])
})

test('components outside renderToMarkup fail with a clear message', async () => {
    const { prerenderToNodeStream } = await import('react-dom/static')
    let message = ''
    await prerenderToNodeStream(<Image src={new Uint8Array(1)} />, {
        onError(error: unknown) {
            message = error instanceof Error ? error.message : String(error)
        },
    }).catch(() => undefined)
    expect(message).toContain('must be rendered through renderToPdf()')
})

test('picks the Web Streams renderer when React offers it', () => {
    expect(resolveStreamMode()).toBe('web')
    expect(resolveStreamMode('node')).toBe('node')
})
