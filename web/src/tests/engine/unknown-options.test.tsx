// Options that do not exist: a warning says that they have no effect, and
// those that should protect the PDF fail. `configurePdf()` refuses all.
import {
    afterAll,
    afterEach,
    beforeAll,
    describe,
    expect,
    test,
} from 'bun:test'
import {
    configurePdf,
    createEngine,
    createWorkerEngine,
    Document,
    type Engine,
    type EngineOptions,
    exportPages,
    getInvoiceFile,
    mergePdfs,
    Page,
    type PdfConfig,
    pdfResponse,
    previewResponse,
    render,
    renderDetailed,
    renderPreview,
    renderToStream,
    type RenderWarning,
    renderXmlInvoice,
    serveRenderWorker,
    type WorkerEngine,
} from '../../index.ts'
import { optionWarnings } from '../../engine/option-names.ts'
import * as React from '../../react.ts'
import { fixture } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { settle } from '../settle.ts'

const letter = (
    <Document>
        <Page />
    </Document>
)
const element = toReact(letter)
const request = new Request('http://localhost/letter.pdf')

/** Not known to the type checker, as in JavaScript. */
function untyped(options: object): Record<string, never> {
    return options as Record<string, never>
}

function previewRequest(): Request {
    return new Request('http://localhost/preview', {
        method: 'POST',
        body: JSON.stringify({ input: {}, request: '' }),
    })
}

let warnings: RenderWarning[] = []
function onWarning(warning: RenderWarning): void {
    warnings.push(warning)
}
afterEach(() => {
    warnings = []
    configurePdf({})
})

let pdf: Uint8Array
/** With `onWarning`, and without anyone who gets the warnings. */
let listening: Engines
let quiet: Engines
async function openEngines(options: EngineOptions): Promise<Engines> {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    const [engine, worker] = await Promise.all([
        createEngine(options),
        createWorkerEngine({ worker: channel.port1, ...options }),
    ])
    return { engine, worker }
}
beforeAll(async () => {
    ;[listening, quiet] = await Promise.all([
        openEngines({ onWarning }),
        openEngines({}),
    ])
    pdf = await quiet.engine.render(letter)
})
afterAll(async () => {
    await Promise.all(
        [listening, quiet].flatMap(({ engine, worker }) => [
            engine.close(),
            worker.close(),
        ]),
    )
})

interface Engines {
    readonly engine: Engine
    readonly worker: WorkerEngine
}

type Run = (
    options: Record<string, never>,
    engines: Engines,
) => Promise<unknown>

/** Every function with the name that its warnings have, on `engine`. */
const functions: readonly (readonly [string, Run, string])[] = [
    [
        'engine.render',
        (extra, { engine }) => engine.render(letter, extra),
        'a render',
    ],
    [
        'engine.renderDetailed',
        (extra, { engine }) => engine.renderDetailed(letter, extra),
        'a render',
    ],
    [
        'engine.renderSync',
        async (extra, { engine }) => engine.renderSync(letter, extra),
        'a render',
    ],
    [
        'engine.renderToStream',
        (extra, { engine }) =>
            new Response(engine.renderToStream(letter, extra)).bytes(),
        'a render',
    ],
    [
        'engine.renderPreview',
        (extra, { engine }) => engine.renderPreview(letter, extra),
        'renderPreview()',
    ],
    [
        'engine.renderMany',
        (extra, { engine }) =>
            Array.fromAsync(engine.renderMany([letter, letter], extra)),
        'renderMany()',
    ],
    [
        'engine.exportPages',
        (extra, { engine }) =>
            engine.exportPages(pdf, { pages: [0], ...extra }),
        'exportPages()',
    ],
    [
        'engine.mergePdfs',
        (extra, { engine }) => engine.mergePdfs([pdf, pdf], extra),
        'mergePdfs()',
    ],
    [
        'engine.getInvoiceFile',
        (extra, { engine }) => engine.getInvoiceFile(pdf, extra),
        'getInvoiceFile()',
    ],
    [
        'worker.render',
        (extra, { worker }) => worker.render(letter, extra),
        'a render',
    ],
    [
        'worker.renderDetailed',
        (extra, { worker }) => worker.renderDetailed(letter, extra),
        'a render',
    ],
    [
        'worker.renderPreview',
        (extra, { worker }) => worker.renderPreview(letter, extra),
        'renderPreview()',
    ],
    [
        'worker.exportPages',
        (extra, { worker }) =>
            worker.exportPages(pdf, { pages: [0], ...extra }),
        'exportPages()',
    ],
    [
        'worker.mergePdfs',
        (extra, { worker }) => worker.mergePdfs([pdf, pdf], extra),
        'mergePdfs()',
    ],
    [
        'worker.getInvoiceFile',
        (extra, { worker }) => worker.getInvoiceFile(pdf, extra),
        'getInvoiceFile()',
    ],
    [
        'pdfResponse',
        (extra, { engine }) =>
            pdfResponse(request, letter, { engine, ...extra }),
        'pdfResponse()',
    ],
    [
        'previewResponse',
        (extra, { engine }) =>
            previewResponse(previewRequest(), () => letter, {
                engine,
                ...extra,
            }),
        'previewResponse()',
    ],
    [
        'renderXmlInvoice',
        (extra, { engine }) =>
            renderXmlInvoice(fixture('zugferd/factur-x.xml'), {
                engine,
                fileName: 'factur-x.xml',
                ...extra,
            }),
        'renderXmlInvoice()',
    ],
    [
        'renderToPdf',
        (extra, { engine }) => React.renderToPdf(element, { engine, ...extra }),
        'renderToPdf()',
    ],
    [
        'renderToPdfDetailed',
        (extra, { engine }) =>
            React.renderToPdfDetailed(element, { engine, ...extra }),
        'renderToPdf()',
    ],
    [
        'renderToPreview',
        (extra, { engine }) =>
            React.renderToPreview(element, { engine, ...extra }),
        'renderToPreview()',
    ],
    [
        'React pdfResponse',
        (extra, { engine }) =>
            React.pdfResponse(request, element, { engine, ...extra }),
        'pdfResponse()',
    ],
    [
        'React previewResponse',
        (extra, { engine }) =>
            React.previewResponse(previewRequest(), () => element, {
                engine,
                ...extra,
            }),
        'previewResponse()',
    ],
]

describe('a render', () => {
    test.each(functions)('%s warns once', async (_name, run, taker) => {
        await run({}, listening)
        expect(warnings).toEqual([])
        const extra = untyped({ watermark: 'Draft', footer: undefined })
        await run(extra, quiet)
        expect(warnings).toEqual([])
        await run(extra, listening)
        expect(warnings).toEqual([
            {
                code: 'UNKNOWN_OPTION',
                message: `\`watermark\` is no option of ${taker} and has no effect`,
            },
        ])
    })

    test.each(functions)(
        '%s refuses a misspelled password',
        async (_name, run, taker) => {
            const failures = await Promise.all(
                ['encrypton', 'userPassword', 'permissions'].map((name) =>
                    settle(
                        (async () =>
                            run(untyped({ [name]: { print: true } }), quiet))(),
                    ),
                ),
            )
            expect(failures.map(String)).toEqual([
                expect.stringContaining(
                    `TypeError: \`encrypton\` is no option of ${taker}`,
                ),
                expect.stringContaining(
                    `TypeError: \`userPassword\` is no option of ${taker}`,
                ),
                expect.stringContaining(
                    `TypeError: \`permissions\` is no option of ${taker}`,
                ),
            ])
        },
    )

    test('warnings suggest the name and are in the result', async () => {
        const options = untyped({ onProgres: () => undefined })
        const [first] = (await renderDetailed(letter, options)).warnings
        expect(first).toEqual({
            code: 'UNKNOWN_OPTION',
            message: '`onProgres` is no option of a render and has no effect',
            suggestion: 'onProgress',
        })
        const { warnings: ofReact } = await React.renderToPdfDetailed(
            element,
            options,
        )
        expect(ofReact[0]).toMatchObject({ suggestion: 'onProgress' })
        const [batch] = await Array.fromAsync(
            quiet.engine.renderMany([letter], untyped({ stopOnErrors: true })),
        )
        expect(batch).toMatchObject({
            ok: true,
            warnings: [{ suggestion: 'stopOnError' }],
        })
    })

    test('a batch warns once, also when the first document fails', async () => {
        const options = untyped({ stopOnErrors: true, onWarning })
        const broken = <Page />
        const results = await Array.fromAsync(
            quiet.engine.renderMany([broken, letter, letter], options),
        )
        expect(
            results.map((result) => result.ok && result.warnings.length),
        ).toEqual([false, 1, 0])
        const failed = await Array.fromAsync(
            quiet.engine.renderMany([broken], options),
        )
        expect(failed).toMatchObject([{ ok: false }])
        expect(warnings).toMatchObject([
            { suggestion: 'stopOnError', index: 0 },
            { suggestion: 'stopOnError', index: 0 },
        ])
    })

    test('a finished PDF is sent with a warning', async () => {
        configurePdf({ onWarning })
        await render(letter)
        const options = untyped({ fileName: 'letter', timeoutMs: 5 })
        expect(pdfResponse(pdf, options).status).toBe(200)
        // Nothing is rendered, so the options for a render have no effect.
        expect(optionWarnings('pdfResponse(pdf)', options)).toMatchObject([
            { suggestion: 'filename' },
            {
                message:
                    '`timeoutMs` is no option of pdfResponse(pdf) and has no effect',
            },
        ])
        expect(() =>
            pdfResponse(pdf, untyped({ encryption: { userPassword: 'x' } })),
        ).toThrow('cannot encrypt a finished PDF')
        expect(() =>
            pdfResponse(pdf, untyped({ encrypton: { userPassword: 'x' } })),
        ).toThrow('`encrypton` is no option of pdfResponse(pdf)')
    })

    test('the message says how to set a password', async () => {
        expect(
            String(await settle(render(letter, untyped({ password: 'x' })))),
        ).toBe(
            "TypeError: `password` is no option of a render; a PDF gets a password with { encryption: { userPassword: '…' } } in its render",
        )
    })

    test('the root functions warn, too', async () => {
        const options = untyped({ watermark: 'Draft', onWarning })
        await render(letter, options)
        await renderPreview(letter, options)
        await new Response(renderToStream(letter, options)).bytes()
        expect(warnings).toHaveLength(3)
        warnings = []
        configurePdf({ onWarning })
        const extra = untyped({ watermark: 'Draft' })
        await exportPages(pdf, { pages: [0], ...extra })
        await mergePdfs([pdf], extra)
        await getInvoiceFile(pdf, extra)
        expect(warnings).toHaveLength(3)
    })
})

describe('an engine', () => {
    test('warns about unknown options', async () => {
        const created = await createEngine(
            untyped({ onWarning, font: [], cache: { imageBytes: 1 } }),
        )
        await created.close()
        expect(warnings).toEqual([
            {
                code: 'UNKNOWN_OPTION',
                message:
                    '`font` is no option of createEngine() and has no effect',
                suggestion: 'fonts',
            },
            {
                code: 'UNKNOWN_OPTION',
                message:
                    '`imageBytes` is no option of `cache` and has no effect',
                suggestion: 'imageBytesMax',
            },
        ])
        warnings = []
        const channel = new MessageChannel()
        serveRenderWorker(channel.port2)
        const threaded = await createWorkerEngine(
            untyped({ onWarning, worker: channel.port1, threads: 2 }),
        )
        await threaded.close()
        expect(warnings).toMatchObject([
            {
                message:
                    '`threads` is no option of createWorkerEngine() and has no effect',
            },
        ])
    })

    test('encryption belongs to a render', async () => {
        const encryption = { userPassword: 'x' }
        expect(
            String(await settle(createEngine(untyped({ encryption })))),
        ).toBe(
            'TypeError: `encryption` is no option of createEngine(); it belongs to a render: render(document, { encryption })',
        )
    })
})

describe('configurePdf()', () => {
    const cases: readonly (readonly [object, string])[] = [
        [
            { font: [] },
            '`font` is no option of configurePdf(); did you mean `fonts`?',
        ],
        [
            { encryption: {} },
            '`encryption` is no option of configurePdf(); it belongs to a render: render(document, { encryption })',
        ],
        [
            { browser: { font: [] } },
            '`font` is no option of `browser`; did you mean `fonts`?',
        ],
        [{ browser: { threads: 2 } }, '`threads` is no option of `browser`'],
        [
            { cache: { imageBytes: 1 } },
            '`imageBytes` is no option of `cache`; did you mean `imageBytesMax`?',
        ],
        [{ browser: { cache: { runs: 1 } } }, '`runs` is no option of `cache`'],
    ]

    test.each(cases)('refuses %j', async (config, message) => {
        expect(() => configurePdf(config as PdfConfig)).toThrow(message)
        configurePdf(() => config)
        expect(String(await settle(render(letter)))).toBe(
            `TypeError: ${message}`,
        )
    })

    test('a function must return an object', async () => {
        for (const value of [undefined, null, 'pdf.config.ts', []]) {
            configurePdf((() => value) as unknown as PdfConfig)
            // eslint-disable-next-line no-await-in-loop -- one configuration after the other
            expect(String(await settle(render(letter)))).toBe(
                "TypeError: The function of configurePdf() must return an object with options, as in () => ({ fonts: ['fonts/Brand.ttf'] })",
            )
        }
    })

    test('names without a value do not count', () => {
        expect(() =>
            configurePdf(untyped({ font: undefined, browser: undefined })),
        ).not.toThrow()
    })
})
