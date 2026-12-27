// What people pass to an engine by mistake: elements of the wrong JSX runtime,
// components and promises instead of elements, and values that no document
// takes. The native, the WebAssembly and the worker engine report the same.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import { createEngine, pdfResponse, RentnerPdfError } from '../../index.ts'
import type { Engine, RenderInput } from '../../index.ts'
import { Document, Page, Text } from '../../components/components.ts'
import * as reactPdf from '../../react.ts'
import { createWorkerEngine, serveRenderWorker } from '../../worker.ts'
import type { WorkerEngine } from '../../worker.ts'
import { settle } from '../settle.ts'

const expected =
    'an element such as <Report /> or a document with a list of pages'
const reactElement =
    'a React element; set jsxImportSource to @rentnerkev/pdf, or use the components and renderToPdf() of @rentnerkev/pdf/react'

function Invoice() {
    return (
        <Document>
            <Page>
                <Text>Invoice</Text>
            </Page>
        </Document>
    )
}

const engines: {
    native?: Engine
    wasm?: Engine
    worker?: WorkerEngine
} = {}

beforeAll(async () => {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    engines.native = await createEngine({ backend: 'native' })
    engines.wasm = await createEngine({ backend: 'wasm' })
    engines.worker = await createWorkerEngine({ worker: channel.port1 })
})

afterAll(async () => {
    await Promise.all(Object.values(engines).map((engine) => engine.close()))
})

/** The error all three engines report for `input`. */
async function mistake(input: unknown): Promise<RentnerPdfError> {
    const errors = await Promise.all(
        [engines.native!, engines.wasm!, engines.worker!].map((engine) =>
            settle(engine.render(input as RenderInput)),
        ),
    )
    const [first] = errors
    if (!(first instanceof RentnerPdfError)) throw first
    for (const error of errors) {
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: first.message,
        })
        expect((error as RentnerPdfError).path).toBe(first.path)
    }
    return first
}

describe('values that are no document', () => {
    test.each<[string, unknown, string]>([
        [
            'an element without jsxImportSource',
            createElement(Document as never, null),
            reactElement,
        ],
        [
            'an element of the React components',
            createElement(reactPdf.Document, null),
            reactElement,
        ],
        ['undefined', undefined, 'undefined'],
        ['null', null, 'null'],
        ['a number', 5, '5'],
        ['HTML', '<h1>Invoice</h1>', '"<h1>Invoice</h1>"'],
        ['the bytes of a PDF', new Uint8Array(8), 'an instance of Uint8Array'],
        ['a list', [<Invoice key="1" />], 'an instance of Array'],
        [
            'a promise',
            Promise.resolve(<Invoice />),
            'a promise; await it first',
        ],
        ['the data', { total: 5 }, 'an object with keys {total}'],
        [
            'data with a field named constructor',
            { constructor: null },
            'an object with keys {constructor}',
        ],
        [
            'data whose constructor has a name that is no text',
            { constructor: { name: { toString: null } } },
            'an object with keys {constructor}',
        ],
        [
            'an element as the pages',
            { pages: <Page /> },
            'an object with keys {pages}',
        ],
    ])('%s', async (_name, input, found) => {
        const error = await mistake(input)
        expect(error.message).toBe(`Expected ${expected}, found ${found}`)
    })

    test('a component names itself in the example', async () => {
        const error = await mistake(Invoice)
        expect(error.message).toBe(
            'Expected an element such as <Invoice /> or a document with a list of pages, found function Invoice',
        )
    })

    test('a module instead of its component', async () => {
        const error = await mistake(reactPdf)
        expect(error.message).toStartWith(
            `Expected ${expected}, found an object with keys {`,
        )
    })

    test('every method of an engine reports it', async () => {
        const element = createElement(
            Document as never,
            null,
        ) as unknown as RenderInput
        const { native, worker } = engines as Required<typeof engines>
        const batch = await Array.fromAsync(native.renderMany([element]))
        const errors = [
            await settle(native.renderDetailed(element)),
            await settle((async () => native.renderSync(element))()),
            await settle(native.renderPreview(element)),
            await settle(new Response(native.renderToStream(element)).bytes()),
            batch[0]?.ok === false ? batch[0].error : undefined,
            await settle(worker.renderDetailed(element)),
            await settle(worker.renderPreview(element)),
            await settle(
                pdfResponse(new Request('https://example.com/'), element),
            ),
        ]
        for (const error of errors) {
            expect(error).toMatchObject({
                code: 'INVALID_DOCUMENT',
                message: `Expected ${expected}, found ${reactElement}`,
            })
        }
    })
})

describe('values inside a document', () => {
    test('a React element inside an element of this package', async () => {
        const child = createElement(Text as never, null) as never
        const error = await mistake(
            <Document>
                <Page>{child}</Page>
            </Document>,
        )
        expect(error.message).toBe(
            `Expected an element, a string or a number as a child, found ${reactElement}`,
        )
        expect(error.componentStack).toContain('in Page')
    })

    test.each<[string, unknown, string, string]>([
        [
            'an empty place in the pages',
            { pages: [null] },
            'invalid value null, expected an object',
            'pages[0]',
        ],
        [
            'an empty place in the children',
            { pages: [{ children: [{ t: 'view', children: [undefined] }] }] },
            'invalid value null, expected an object',
            'pages[0].children[0].children[0]',
        ],
        [
            'an empty place in a row',
            {
                pages: [
                    {
                        children: [
                            {
                                t: 'table',
                                children: [{ t: 'row', children: [null] }],
                            },
                        ],
                    },
                ],
            },
            'invalid value null, expected an object',
            'pages[0].children[0].children[0].children[0]',
        ],
        [
            'null for optional fields',
            { pages: [{ header: null }] },
            'omit the optional field instead of passing null',
            'pages[0].header',
        ],
        [
            'an element of the own JSX runtime in a factory',
            { pages: [{ children: [<Text key="1">x</Text>] }] },
            'missing field `t`',
            'pages[0].children[0]',
        ],
        [
            'a page size that does not exist',
            { pages: [{ size: 'A9' }] },
            'invalid value "A9", expected one of "A0", "A1", "A2", "A3", "A4", "A5", "A6", "B4", "B5", "Letter", "Legal", "Tabloid" or a size such as { width: "100mm", height: "62mm" }',
            'pages[0].size',
        ],
        [
            'a unit that does not exist',
            { pages: [{ size: { width: '10 cmm', height: 5 } }] },
            'invalid value "10 cmm", expected a number of points or a length such as "100mm" (mm, cm, in, pt or px)',
            'pages[0].size.width',
        ],
        [
            'a length that is no length',
            { pages: [{ style: { width: true } }] },
            'invalid value true, expected a number of points or a CSS length such as "10mm"',
            'pages[0].style.width',
        ],
        [
            'a keyword as a number',
            { pages: [{ style: { fontWeight: 'bold' } }] },
            'invalid value "bold", expected a whole number',
            'pages[0].style.fontWeight',
        ],
        [
            'a style as a string',
            { pages: [{ style: 'color: red' }] },
            'invalid value "color: red", expected an object',
            'pages[0].style',
        ],
        [
            'an object as a class name',
            { pages: [{ className: { root: true } }] },
            'invalid value {…}, expected a string',
            'pages[0].className',
        ],
        [
            'a keyword that does not exist',
            { pages: [{ orientation: 'upright' }] },
            'invalid value "upright", expected one of "portrait", "landscape"',
            'pages[0].orientation',
        ],
    ])('%s', async (_name, input, message, path) => {
        const error = await mistake(input)
        expect(error.message).toBe(`${message} (at ${path})`)
        expect(error.path).toBe(path)
    })

    test('React reports the attribute of a wrong page size', async () => {
        const size = 'A9' as never
        const root = createElement(
            reactPdf.Document,
            null,
            createElement(reactPdf.Page, { size }),
        )
        const error = await settle(reactPdf.renderToPdf(root))
        expect(error).toMatchObject({
            code: 'INVALID_DOCUMENT',
            message: expect.stringContaining(
                'attribute `size` of <rpdf-page>: invalid value "A9", expected one of "A0", "A1",',
            ),
        })
    })
})
