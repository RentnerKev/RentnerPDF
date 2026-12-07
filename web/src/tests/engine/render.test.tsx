import { describe, expect, test } from 'bun:test'
import {
    Document,
    document,
    page,
    Page,
    render,
    Text,
    text,
} from '../../index.ts'
import { pdfText } from '../fixtures.ts'

describe('render', () => {
    test('renders elements and IR documents with the default engine', async () => {
        const fromJsx = await render(
            <Document title="Default engine">
                <Page>
                    <Text>Hello from the bundled font</Text>
                </Page>
            </Document>,
        )
        const fromFactories = await render(
            document({ title: 'Default engine' }, [
                page({}, [text('Hello from the bundled font')]),
            ]),
        )
        expect(pdfText(fromJsx)).toStartWith('%PDF-')
        expect(Buffer.compare(fromJsx, fromFactories)).toBe(0)
    })
})
