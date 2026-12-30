// `file()`: files of the project in a document, read by the render, in both
// JSX paths and the factories. Strings are never read as paths.
import { afterAll, beforeAll, describe, expect, spyOn, test } from 'bun:test'
import fs, { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { encodeDocument } from '../../engine/encode.ts'
import {
    Cell,
    createEngine,
    createWorkerEngine,
    document,
    Document,
    type Engine,
    file,
    image,
    Image,
    page,
    Page,
    Row,
    serveRenderWorker,
    svg,
    Svg,
    Table,
    text,
    Text,
    view,
    View,
} from '../../index.ts'
import * as React from '../../react.ts'
import { fixture, pdfText } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

/** The same document with `file()` and with the bytes of the files. */
const sources = {
    paths: (name: string) => file(`fixtures/${name}`),
    urls: (name: string) => file(pathToFileURL(`fixtures/${name}`)),
    bytes: fixture,
}
type Read = (name: string) => ReturnType<typeof sources.bytes | typeof file>

function report(read: Read) {
    const attachments = [
        { name: 'photo.jpg', src: read('images/photo.jpg') },
        { name: 'copy.jpg', src: read('images/photo.jpg') },
    ]
    return (
        <Document attachments={attachments}>
            <Page
                letterhead={read('pdf/letterhead.pdf')}
                last={{ letterhead: { src: read('pdf/letterhead.pdf') } }}
                background={read('images/photo.jpg')}
            >
                <Image src={read('images/photo.jpg')} alt="" />
                <View background={read('images/rgba.png')}>
                    <Svg src={read('images/seal.svg')} alt="" />
                </View>
                <Table columns={[{ width: '1fr' }]}>
                    <Row background={read('images/chart.svg')}>
                        <Cell background={read('images/rgb.png')}>
                            <Text>Total</Text>
                        </Cell>
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

function factories(read: Read) {
    return document({}, [
        page({ letterhead: read('pdf/letterhead.pdf') }, [
            image({ src: read('images/photo.jpg') }),
            view({ background: read('images/rgba.png') }, [
                svg({ src: read('images/seal.svg') }),
            ]),
        ]),
    ])
}

async function messageOf(run: () => Promise<unknown>): Promise<string> {
    return String(await settle(run()))
}

describe.each(['native', 'wasm'] as const)('%s', (backend) => {
    let engine: Engine
    beforeAll(async () => {
        engine = await createEngine({ backend })
    })
    afterAll(() => engine.close())

    test('file() gives the same PDF as the bytes', async () => {
        const expected = await engine.render(report(sources.bytes))
        const nodes = await engine.render(factories(sources.bytes))
        for (const read of [sources.paths, sources.urls]) {
            expect(same(engine.renderSync(report(read)), expected)).toBe(true)
            // eslint-disable-next-line no-await-in-loop -- one kind of source after the other
            const [own, react, built] = await Promise.all([
                engine.render(report(read)),
                React.renderToPdf(toReact(report(read)), { engine }),
                engine.render(factories(read)),
            ])
            expect(same(own, expected)).toBe(true)
            expect(same(react, expected)).toBe(true)
            expect(same(built, nodes)).toBe(true)
        }
    })
})

test('a worker gets the bytes', async () => {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    const [worker, engine] = await Promise.all([
        createWorkerEngine({ worker: channel.port1 }),
        createEngine({ backend: 'wasm' }),
    ])
    const [own, expected] = await Promise.all([
        worker.render(report(sources.paths)),
        engine.render(report(sources.bytes)),
    ])
    expect(same(own, expected)).toBe(true)
    await Promise.all([worker.close(), engine.close()])
})

function picture() {
    return image({ src: sources.paths('images/photo.jpg') })
}

function attached() {
    return { name: 'photo.jpg', src: sources.paths('images/photo.jpg') }
}

test('a render reads a file once, and the next render reads it again', async () => {
    const reading = spyOn(fs, 'readFileSync')
    try {
        encodeDocument(factories(sources.paths))
        const { assets } = encodeDocument(
            document({ attachments: [attached(), attached()] }, [
                page({}, [picture(), picture()]),
            ]),
        )
        const photos = reading.mock.calls.filter(([path]) =>
            String(path).endsWith('photo.jpg'),
        )
        expect(photos).toHaveLength(2)
        // One buffer for the pictures, and one for each attachment.
        expect(assets).toHaveLength(3)
    } finally {
        reading.mockRestore()
    }
})

test('a changed file shows in the next render', async () => {
    const folder = mkdtempSync(join(tmpdir(), 'rentnerpdf-files-'))
    const engine = await createEngine()
    try {
        const path = join(folder, 'logo.svg')
        const letter = (
            <Document>
                <Page>
                    <Svg src={file(path)} alt="Logo" />
                </Page>
            </Document>
        )
        copyFileSync('fixtures/images/seal.svg', path)
        const first = await engine.render(letter)
        copyFileSync('fixtures/images/chart.svg', path)
        expect(same(first, await engine.render(letter))).toBe(false)
    } finally {
        await engine.close()
        rmSync(folder, { recursive: true, force: true })
    }
})

describe('errors', () => {
    const missing = 'images/missing.png'
    const full = resolve(missing)
    const places = {
        'image src': <Image src={file(missing)} alt="" />,
        'svg src': <Svg src={file(missing)} alt="" />,
        background: <View background={file(missing)} />,
    }

    test.each(Object.entries(places))(
        'a missing file of %s is named',
        async (name, element) => {
            const letter = (
                <Document>
                    <Page>{element}</Page>
                </Document>
            )
            const engine = await createEngine()
            const expected = `RentnerPdfError: ${name}: there is no file ${full}. A path starts at the working directory`
            const own = await settle(engine.render(letter))
            expect(String(own)).toStartWith(expected)
            expect(own).toMatchObject({
                code: 'INVALID_DOCUMENT',
                path: `pages[0].children[0].${name === 'background' ? name : 'src'}`,
            })
            const react = await settle(
                React.renderToPdf(toReact(letter), { engine }),
            )
            expect(String(react)).toStartWith(expected)
            expect(react).toMatchObject({ code: 'INVALID_DOCUMENT' })
            await engine.close()
        },
    )

    test('letterheads and attachments name the file, too', async () => {
        const src = file(missing)
        const documents = [
            [<Document attachments={[{ name: 'a', src }]} />, 'attachment src'],
            [
                <Document>
                    <Page letterhead={src} />
                </Document>,
                'letterhead src',
            ],
            [
                <Document>
                    <Page first={{ letterhead: src }} />
                </Document>,
                'letterhead src',
            ],
        ] as const
        const engine = await createEngine()
        for (const [input, name] of documents) {
            const expected = `RentnerPdfError: ${name}: there is no file ${full}`
            // eslint-disable-next-line no-await-in-loop -- one document after the other
            const own = await messageOf(() => engine.render(input))
            expect(own).toStartWith(expected)
            // eslint-disable-next-line no-await-in-loop -- one document after the other
            const react = await messageOf(() =>
                React.renderToPdf(toReact(input), { engine }),
            )
            expect(react).toStartWith(expected)
        }
        await engine.close()
    })

    test('strings and values from JSON are no files', () => {
        const values: readonly unknown[] = [
            'fixtures/images/photo.jpg',
            JSON.parse('{"path":"fixtures/images/photo.jpg"}'),
            JSON.parse(JSON.stringify(sources.paths('images/photo.jpg'))),
        ]
        for (const value of values) {
            const src = value as string
            expect(() =>
                encodeDocument(document({}, [page({}, [image({ src })])])),
            ).toThrow("or file('logo.png') for a file of your project")
            expect(() =>
                encodeDocument(document({}, [page({}, [svg({ src })])])),
            ).toThrow("or file('logo.svg') for a file of your project")
            expect(() =>
                encodeDocument(
                    document({}, [page({ letterhead: { src } as never })]),
                ),
            ).toThrow("or file('letterhead.pdf')")
        }
    })

    test('wrong paths are explained', () => {
        const cases = [
            [undefined, "takes the path of a file, such as file('logo.png')"],
            ['', "takes the path of a file, such as file('logo.png')"],
            [
                'https://cdn.example.test/logo.png?token=secret',
                'reads from the disk; pass the bytes or a data URL instead of https://cdn.example.test/logo.png',
            ],
            [
                new URL('https://cdn.example.test/logo.png'),
                'reads from the disk; pass the bytes or a data URL instead of',
            ],
            ['fixtures/images', 'cannot read'],
        ] as const
        for (const [path, message] of cases) {
            const src = file(path as string)
            const input = document({}, [page({}, [image({ src })])])
            expect(() => encodeDocument(input)).toThrow(message)
            expect(() => encodeDocument(input)).not.toThrow('secret')
        }
    })

    test('without a disk, the message says what to pass', () => {
        const builtin = process.getBuiltinModule.bind(process)
        process.getBuiltinModule = undefined as never
        try {
            const src = file('images/logo.png')
            expect(() =>
                encodeDocument(document({}, [page({}, [image({ src })])])),
            ).toThrow(
                'image src: file() needs the disk of a server, which a browser and a Cloudflare Worker do not have: import or fetch images/logo.png and pass its bytes or a data URL',
            )
        } finally {
            process.getBuiltinModule = builtin
        }
    })
})

test('a letterhead takes the bytes of a PDF as they are', () => {
    const bytes = fixture('pdf/letterhead.pdf')
    const { buffer } = new Uint8Array(bytes)
    for (const src of [bytes, buffer]) {
        const expected = page({ letterhead: { src } })
        expect(page({ letterhead: src })).toEqual(expected)
    }
    const { assets } = encodeDocument(
        document({}, [page({ letterhead: bytes }, [text('Letter')])]),
    )
    expect(assets).toEqual([bytes])
    expect(pdfText(bytes)).toStartWith('%PDF-')
})
