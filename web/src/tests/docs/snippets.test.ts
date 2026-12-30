// The code blocks of the guides in `snippetDocuments` come from the snippet
// files next to this test or from examples/ (`bun run docs:snippets`). This
// test fails when a guide drifts from its snippets, and renders the snippet
// modules in `modules`: they run in a temporary working directory that holds
// the files they read (logo.png, fonts/, letterhead.pdf, src/styles.css).
// Snippets that start a server or need Wrangler are only type-checked.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import {
    copyFileSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    snippetDocuments,
    syncSnippets,
} from '../../../../scripts/docs/snippets.ts'
import { createElement } from 'react'
import { renderToString } from 'react-dom/server'
import packageJson from '../../../../package.json' with { type: 'json' }
import type {
    DocumentInput,
    Engine,
    Invoice,
    InvoiceInput,
    PdfBytes,
    RenderProgress,
    RenderResult,
    WorkerEngine,
    XmlInvoiceReport,
    XmlInvoiceValidation,
} from '../../index.ts'
import {
    createInvoice,
    document as documentOf,
    getInvoiceFile,
    invoiceToXml,
    page,
    render,
    renderDetailed,
    text as textOf,
    validateXmlInvoice,
} from '../../index.ts'
import {
    lineTable,
    noteLines,
    paymentLines,
    referenceLines,
    titleText,
    totalsTable,
} from '../../invoice/presentation.ts'
import { jsx } from '../../jsx-runtime.ts'
import type { PdfElement } from '../../jsx/Types/element.types.ts'
import { renderToPdfDetailed } from '../../react.ts'
import { decrypted, permissionEntry } from '../engine/decrypted.ts'
import { pageCount, pdfText } from '../fixtures.ts'
import type {
    Context,
    Handler,
    Reply,
} from './recipes/node-and-bun/frameworks.tsx'

const root = fileURLToPath(new URL('../../../../', import.meta.url))
function read(file: string): string {
    return readFileSync(join(root, file), 'utf8').replaceAll('\r\n', '\n')
}

function isPdf(bytes: Uint8Array): boolean {
    return new TextDecoder().decode(bytes.subarray(0, 5)) === '%PDF-'
}

function sha256(bytes: Uint8Array): string {
    return createHash('sha256').update(bytes).digest('hex')
}

/** The Factur-X PDF and the XRechnung that an example app opens. */
function exampleInvoices(
    example: string,
): [pdf: Uint8Array<ArrayBuffer>, xml: Uint8Array<ArrayBuffer>] {
    function bytes(name: string) {
        return new Uint8Array(
            readFileSync(join(root, 'examples', example, 'public', name)),
        )
    }
    return [bytes('invoice.pdf'), bytes('xrechnung.xml')]
}

const modules = [
    'usage/quick-start.tsx',
    'usage/engine.tsx',
    'usage/react.tsx',
    'usage/factories.tsx',
    'usage/components.tsx',
    'usage/styling.tsx',
    'usage/tables.tsx',
    'usage/templates.tsx',
    'usage/assets.tsx',
    'usage/files.tsx',
    'usage/accessibility.tsx',
    'usage/page-export.ts',
    'usage/merge-pdfs.ts',
    'usage/encryption.tsx',
    'usage/notes.tsx',
    'usage/qr-codes.tsx',
    'usage/received-invoice.ts',
    'usage/forms.tsx',
    'usage/errors.tsx',
    'usage/i18n.tsx',
    'usage/performance.tsx',
    'usage/standards.tsx',
    'usage/preview/preview.tsx',
    'usage/preview/download.tsx',
    'usage/preview/pdf-link.tsx',
    'usage/preview/worker-engine.ts',
    'usage/preview/live-preview.tsx',
    'usage/preview/viewer-forms.tsx',
    'usage/preview/preview-route.tsx',
    'usage/preview/viewer-control.tsx',
    'usage/preview/viewer-preload.tsx',
    'migration/mapping.tsx',
    'migration/invoice.tsx',
    'migration/pdfmake.ts',
    'migration/pdfkit.tsx',
    'recipes/zugferd.tsx',
    'recipes/zugferd-own-layout.tsx',
    'recipes/zugferd-down-payment.ts',
    'recipes/zugferd-correction.ts',
    'recipes/zugferd-direct-debit.ts',
    'recipes/zugferd-eu-delivery.ts',
    'recipes/zugferd-upload.ts',
    'recipes/zugferd-steps.ts',
    'recipes/zugferd-report.ts',
    'recipes/zugferd-xml-view.ts',
    'recipes/node-and-bun/frameworks.tsx',
] as const

const recipeParty = {
    name: 'Muster IT GmbH',
    address: { city: 'Musterstadt', postalCode: '12345', countryCode: 'DE' },
    vatId: 'DE123456789',
}

/** What the invoices of the ZUGFeRD recipe have in common. */
const recipeOrder: Omit<InvoiceInput, 'lines'> = {
    number: 'RE-2026-0043',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    seller: recipeParty,
    buyer: recipeParty,
    tax: 19,
}

type Module = Record<string, unknown>
const loaded = new Map<string, Module>()
const cwd = process.cwd()
let workspace = ''

function exported<T>(module: string, name: string): T {
    const value = loaded.get(module)?.[name]
    if (value === undefined) throw new Error(`${module} exports no ${name}`)
    return value as T
}

function cleanResult(module: string, name = 'result'): RenderResult {
    const result = exported<RenderResult>(module, name)
    expect(isPdf(result.pdf)).toBe(true)
    expect(result.warnings).toEqual([])
    return result
}

beforeAll(async () => {
    workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-docs-'))
    mkdirSync(join(workspace, 'fonts'))
    mkdirSync(join(workspace, 'src'))
    function copy(from: string, to: string): void {
        copyFileSync(join(root, from), join(workspace, to))
    }
    copy('fixtures/images/rgb.png', 'logo.png')
    copy('fixtures/images/seal.svg', 'logo.svg')
    copy('fixtures/images/photo.jpg', 'cover.jpg')
    copy('fixtures/pdf/letterhead.pdf', 'letterhead.pdf')
    copy('fixtures/e-invoices/all-fields-credit-note.ubl.xml', 'xrechnung.xml')
    copy('web/src/fonts/NotoSans-Regular.ttf', 'fonts/Brand-Regular.ttf')
    copy('web/src/fonts/NotoSans-Bold.ttf', 'fonts/Brand-Bold.ttf')
    copy(
        'fixtures/fonts/NotoSansHebrew-Regular.ttf',
        'fonts/NotoSansHebrew-Regular.ttf',
    )
    copy(
        'fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf',
        'fonts/NotoColorEmoji.ttf',
    )
    copy(
        'fixtures/fonts/OpenSans-Variable-Subset.ttf',
        'fonts/OpenSans-Variable.ttf',
    )
    writeFileSync(
        join(workspace, 'src/styles.css'),
        "@import 'tailwindcss';\n\n@theme {\n    --color-brand: #0f766e;\n}\n",
    )
    writeFileSync(
        join(workspace, 'report.pdf'),
        await render({ pages: Array.from({ length: 5 }, () => ({})) }),
    )
    writeFileSync(join(workspace, 'letter.pdf'), await render({ pages: [{}] }))
    // The tests stay there: `file()` reads when a document is rendered.
    process.chdir(workspace)
    const imported = await Promise.all(
        modules.map(
            async (module) =>
                (await import(new URL(module, import.meta.url).href)) as Module,
        ),
    )
    for (const [index, module] of modules.entries()) {
        loaded.set(module, imported[index] ?? {})
    }
})

afterAll(() => {
    process.chdir(cwd)
    if (workspace !== '') rmSync(workspace, { recursive: true, force: true })
})

describe('guides', () => {
    for (const document of snippetDocuments) {
        test(`${document} matches its snippets`, () => {
            const markdown = read(document)
            const result = syncSnippets(markdown, read)
            expect(result.problems).toEqual([])
            expect(result.markdown).toBe(markdown)
        })
    }
})

describe('usage snippets', () => {
    test('quick start writes a PDF', () => {
        const pdf = exported<Uint8Array>('usage/quick-start.tsx', 'pdf')
        expect(isPdf(pdf)).toBe(true)
        expect(readFileSync(join(workspace, 'invoice.pdf'))).toEqual(
            Buffer.from(pdf),
        )
    })

    test('engine methods render the same bytes', () => {
        const module = 'usage/engine.tsx'
        const pdf = exported<Uint8Array>(module, 'pdf')
        expect(exported<Uint8Array>(module, 'sameBytes')).toEqual(pdf)
        expect(exported<number>(module, 'pageCount')).toBe(1)
        expect(exported<unknown[]>(module, 'warnings')).toEqual([])
        expect(exported<unknown[]>(module, 'diagnostics')).toEqual([])
        expect(exported<string>(module, 'backend')).toBe('wasm')
        expect(exported<string>(module, 'version')).toBe(packageJson.version)
        expect(exported<Engine>(module, 'service').threads).toBe(4)
        expect(exported<string>(module, 'cancelled')).toBe('ABORTED')
        expect(exported<Uint8Array>(module, 'inTime')).toEqual(pdf)
        expect(exported<Uint8Array>(module, 'report')).toEqual(pdf)
        expect(exported<string>(module, 'shown')).toBe('100 %')
        const progressLabel = exported<(progress: RenderProgress) => string>(
            module,
            'progressLabel',
        )
        expect(
            progressLabel({
                stage: 'write',
                page: 4,
                pages: 134,
                fraction: 0.6,
            }),
        ).toBe('Page 4 of 134')
        expect(progressLabel({ stage: 'layout', fraction: 0.452 })).toBe('45 %')
        expect(exported<number>(module, 'batchPages')).toBe(3)
        cleanResult(module, 'greeting')
        expect(exported<string>(module, 'closedCode')).toBe('ENGINE_CLOSED')
    })

    test('a streamed response carries the PDF', async () => {
        const download = exported<() => Response>(
            'usage/engine.tsx',
            'download',
        )
        const response = download()
        expect(response.headers.get('content-disposition')).toBe(
            'attachment; filename="letter.pdf"',
        )
        const body = new Uint8Array(await response.arrayBuffer())
        expect(body).toEqual(exported<PdfBytes>('usage/engine.tsx', 'pdf'))
    })

    test('a request gets the PDF under its name', async () => {
        const letterPdf = exported<(request: Request) => Promise<Response>>(
            'usage/engine.tsx',
            'letterPdf',
        )
        const response = await letterPdf(new Request('http://localhost/'))
        expect(Object.fromEntries(response.headers)).toEqual({
            'cache-control': 'no-store',
            'content-disposition':
                'inline; filename="Letter to M_ller & S_hne.pdf"; ' +
                "filename*=UTF-8''Letter%20to%20M%C3%BCller%20%26%20S%C3%B6hne.pdf",
            'content-type': 'application/pdf',
        })
        expect(await response.bytes()).toEqual(
            exported<PdfBytes>('usage/engine.tsx', 'pdf'),
        )
    })

    test('React route handler returns a PDF response', async () => {
        const answer = exported<
            (request: Request, id: string) => Promise<Response>
        >('usage/react.tsx', 'answer')
        const response = await answer(
            new Request('http://localhost/'),
            '2026-001',
        )
        expect(response.headers.get('content-type')).toBe('application/pdf')
        expect(isPdf(new Uint8Array(await response.arrayBuffer()))).toBe(true)
    })

    test('factories render and renderToIr returns the IR', () => {
        const module = 'usage/factories.tsx'
        expect(isPdf(exported<Uint8Array>(module, 'pdf'))).toBe(true)
        expect(exported(module, 'ir')).toMatchObject({
            pages: [{ children: [{ t: 'text', text: 'Hello' }] }],
        })
    })

    test('components render', () => {
        const pdf = exported<Uint8Array>('usage/components.tsx', 'pdf')
        expect(isPdf(pdf)).toBe(true)
        expect(pageCount(pdf)).toBeGreaterThanOrEqual(5)
    })

    test('styling and themes render without warnings', () => {
        cleanResult('usage/styling.tsx')
        cleanResult('usage/styling.tsx', 'appResult')
        cleanResult('usage/styling.tsx', 'letterResult')
        expect(
            exported<unknown[]>('usage/styling.tsx', 'themeWarnings'),
        ).toEqual([])
        const twMerge = exported<(classes: string) => string>(
            'usage/styling.tsx',
            'twMerge',
        )
        expect(twMerge('widows-2 widows-3')).toBe('widows-3')
    })

    test('tables, templates and assets render without warnings', () => {
        expect(cleanResult('usage/tables.tsx').pageCount).toBeGreaterThan(10)
        expect(cleanResult('usage/templates.tsx').pageCount).toBeGreaterThan(3)
        cleanResult('usage/assets.tsx')
        cleanResult('usage/files.tsx')
    })

    test('the accessible report renders as PDF/UA-1 without warnings', () => {
        const pdf = pdfText(cleanResult('usage/accessibility.tsx').pdf)
        expect(pdf).toContain('/StructTreeRoot')
        expect(pdf).toContain('pdfuaid:part>1<')
    })

    test('page export keeps the selection and names an invalid page', () => {
        const module = 'usage/page-export.ts'
        const pdf = exported<Uint8Array>(module, 'pdf')
        expect(pageCount(pdf)).toBe(4)
        expect(pdfText(pdf).match(/\/Rotate 90/g)).toHaveLength(1)
        expect(exported<string>(module, 'problem')).toBe(
            'INVALID_PAGE_SELECTION at pages[1]',
        )
    })

    test('merging keeps the selection of every file', () => {
        const pdf = exported<Uint8Array>('usage/merge-pdfs.ts', 'pdf')
        expect(pageCount(pdf)).toBe(4)
    })

    test('PDFs open with their password or ask readers for restraint', async () => {
        const module = 'usage/encryption.tsx'
        const payslip = await exported<
            (employee: {
                name: string
                pdfPassword: string
            }) => Promise<Uint8Array>
        >(
            module,
            'payslipPdf',
        )({ name: 'Erika Musterfrau', pdfPassword: 'Grüße 2026' })
        expect(decrypted(payslip, '')).toBeUndefined()
        expect(decrypted(payslip, 'Grüße 2026')).toBeDefined()

        const offer = exported<Uint8Array>('usage/merge-pdfs.ts', 'pdf')
        const readOnly = await exported<
            (pdf: Uint8Array, ownerPassword: string) => Promise<Uint8Array>
        >(module, 'readOnly')(offer, 'change')
        expect(decrypted(readOnly, '')).toBeDefined()
        // Neither copying nor changes, comments, forms and pages.
        expect(~permissionEntry(readOnly) & 0b1111_0011_1100).toBe(
            0b0101_0011_1000,
        )
    })

    test('errors, warnings, strict mode and diagnostics are as documented', () => {
        const module = 'usage/errors.tsx'
        expect(exported<string>(module, 'report')).toStartWith(
            'INVALID_DOCUMENT: ',
        )
        expect(exported<unknown[]>(module, 'warnings')).toMatchObject([
            { code: 'UNKNOWN_CLASS', className: 'pading-4', suggestion: 'p-4' },
            { code: 'IGNORED_VARIANT', className: 'hover:underline' },
        ])
        expect(exported<string[]>(module, 'log')).toEqual([
            expect.stringMatching(/^UNKNOWN_CLASS: .*pages\[0\]/),
            expect.stringMatching(/^IGNORED_VARIANT: .*pages\[0\]/),
        ])
        expect(exported<string>(module, 'strictCode')).toBe('UNSUPPORTED_CLASS')
        expect(exported<string>(module, 'strictWarning')).toBe('UNKNOWN_CLASS')
        expect(exported<unknown[]>(module, 'diagnostics')).toMatchObject([
            {
                pageIndex: 0,
                reason: 'KEEP_TOGETHER',
                path: 'pages[0].children[1]',
            },
        ])
        // The tint of the padding.
        const framed = pdfText(exported<Uint8Array>(module, 'framed'))
        expect(framed.includes('/ca 0.2')).toBe(true)
    })

    test('right-to-left, emoji and variable font snippets render cleanly', () => {
        expect(cleanResult('usage/i18n.tsx').pageCount).toBe(1)
        expect(cleanResult('usage/i18n.tsx', 'variableResult').pageCount).toBe(
            1,
        )
    })

    test('PDF/A with an attachment renders without warnings', () => {
        const pdf = Buffer.from(cleanResult('usage/standards.tsx').pdf)
        const text = pdf.toString('latin1')
        expect(text).toContain('<pdfaid:part>3</pdfaid:part>')
        expect(text).toContain('/AFRelationship/Data')
        const filed = Buffer.from(
            cleanResult('usage/standards.tsx', 'xmpResult').pdf,
        ).toString('latin1')
        expect(filed).toContain(
            '<archive:retentionYears>10</archive:retentionYears>',
        )
        expect(filed).toContain(
            '<pdfaProperty:name>recordId</pdfaProperty:name>',
        )
    })

    test('batch renders one PDF per customer', () => {
        const pdfs = exported<Uint8Array[]>('usage/performance.tsx', 'pdfs')
        expect(pdfs).toHaveLength(20)
        expect(pdfs.every(isPdf)).toBe(true)
    })
})

describe('browser preview snippets', () => {
    const draft = { number: '2026-001', customer: 'Beispiel AG' }

    test.each([
        ['preview.tsx', 'InvoicePreview', '<p>Rendering …</p>'],
        [
            'download.tsx',
            'InvoiceDownload',
            '<button type="button">Download</button>',
        ],
        ['pdf-link.tsx', 'InvoiceLink', '<p>Rendering …</p>'],
        ['pdf-link.tsx', 'InvoiceFrame', '<p>Rendering …</p>'],
    ])('a server renders %s without an engine', (module, name, markup) => {
        const component = exported<(props: { draft: unknown }) => null>(
            `usage/preview/${module}`,
            name,
        )
        expect(renderToString(createElement(component, { draft }))).toBe(markup)
    })

    for (const name of ['pdfEngine', 'engineInOwnWorker'])
        test(`${name}() renders the document in a Worker`, async () => {
            const engine = await exported<() => Promise<WorkerEngine>>(
                'usage/preview/worker-engine.ts',
                name,
            )()
            const result = await engine.renderDetailed(
                documentOf({}, [page({}, [textOf(draft.customer)])]),
            )
            expect(isPdf(result.pdf)).toBe(true)
            expect(result.warnings).toEqual([])
            await engine.close()
        })
})

describe('live preview snippets', () => {
    const draft = { number: '2026-001', customer: 'Beispiel AG' }

    test('server rendering shows the fallback', () => {
        const component = exported<(props: object) => null>(
            'usage/preview/live-preview.tsx',
            'ServerPreview',
        )
        expect(
            renderToString(createElement(component, { draft } as object)),
        ).toContain('Rendering …')
    })

    test('the route answers with the pages for the preview', async () => {
        const post = exported<(request: Request) => Promise<Response>>(
            'usage/preview/preview-route.tsx',
            'POST',
        )
        const response = await post(
            new Request('https://example.com/api/invoice-preview', {
                method: 'POST',
                body: JSON.stringify({ input: draft, request: '' }),
            }),
        )
        const bytes = new Uint8Array(await response.arrayBuffer())
        expect(new TextDecoder().decode(bytes.subarray(0, 4))).toBe('RPDL')

        const refused = await post(
            new Request('https://example.com/api/invoice-preview', {
                method: 'POST',
                body: JSON.stringify({ input: { number: 1 }, request: '' }),
            }),
        )
        expect(refused.status).toBe(400)
    })
})

describe('migration snippets', () => {
    test('the mapping examples render, write and wrap the PDF', async () => {
        const module = 'migration/mapping.tsx'
        const pdf = exported<PdfBytes>(module, 'pdf')
        expect(isPdf(pdf)).toBe(true)
        expect(pageCount(pdf)).toBeGreaterThanOrEqual(3)
        const response = exported<Response>(module, 'response')
        expect(new Uint8Array(await response.arrayBuffer())).toEqual(pdf)
        expect(exported<Blob>(module, 'blob').size).toBe(pdf.byteLength)
    })

    test('the S2 invoice renders on one page without warnings', async () => {
        const module = 'migration/invoice.tsx'
        expect(isPdf(exported<Uint8Array>(module, 'pdf'))).toBe(true)
        const InvoiceDocument = exported<(props: { invoice: unknown }) => null>(
            module,
            'InvoiceDocument',
        )
        const result = await renderToPdfDetailed(
            createElement(InvoiceDocument, {
                invoice: exported(module, 'sampleInvoice'),
            }),
            { engine: exported<Engine>(module, 'engine') },
        )
        expect(result.warnings).toEqual([])
        expect(result.pageCount).toBe(1)
    })
})

describe('pdfmake migration snippets', () => {
    test('definition, content and table examples render', async () => {
        const module = 'migration/pdfmake.ts'
        const engine = exported<Engine>(module, 'engine')
        const results = await Promise.all(
            ['confirmation', 'brochure', 'order'].map((name) =>
                engine.renderDetailed(exported<DocumentInput>(module, name)),
            ),
        )
        for (const result of results) {
            expect(isPdf(result.pdf)).toBe(true)
            expect(result.warnings).toEqual([])
        }
        expect(exported<number>(module, 'pages')).toBe(3)
        const pdf = exported<PdfBytes>(module, 'pdf')
        expect(readFileSync(join(workspace, 'order-confirmation.pdf'))).toEqual(
            Buffer.from(pdf),
        )
        const response = exported<Response>(module, 'response')
        expect(new Uint8Array(await response.arrayBuffer())).toEqual(pdf)
    })

    test('the factory invoice renders on one page without warnings', async () => {
        const module = 'migration/pdfmake.ts'
        const invoiceDocument = exported<(invoice: unknown) => DocumentInput>(
            module,
            'invoiceDocument',
        )
        const result = await exported<Engine>(module, 'engine').renderDetailed(
            invoiceDocument(exported('migration/invoice.tsx', 'sampleInvoice')),
        )
        expect(result.warnings).toEqual([])
        expect(result.pageCount).toBe(1)
        expect(exported<Uint8Array>(module, 'invoicePdf')).toEqual(result.pdf)
    })
})

describe('PDFKit migration snippets', () => {
    test('the letter and the graphics render without warnings', () => {
        expect(cleanResult('migration/pdfkit.tsx').pageCount).toBe(1)
        expect(
            cleanResult('migration/pdfkit.tsx', 'graphicsResult').pageCount,
        ).toBe(1)
    })

    test('the statement repeats its table over three pages', async () => {
        const module = 'migration/pdfkit.tsx'
        const result = await exported<Engine>(module, 'engine').renderDetailed(
            exported(module, 'statement'),
        )
        expect(result.warnings).toEqual([])
        expect(result.pageCount).toBe(3)
        expect(exported<Uint8Array>(module, 'pdf')).toEqual(result.pdf)
        expect(readFileSync(join(workspace, 'statement.pdf'))).toEqual(
            Buffer.from(result.pdf),
        )
    })
})

describe('recipe snippets', () => {
    test('the ZUGFeRD invoice is PDF/A-3b on stationery with its XML attached', () => {
        const result = cleanResult('recipes/zugferd.tsx')
        expect(result.pageCount).toBe(1)
        const pdf = readFileSync(join(workspace, 'RE-2026-0042.pdf'))
        expect(Buffer.compare(pdf, result.pdf)).toBe(0)
        const text = pdf.toString('latin1')
        expect(text).toContain('<pdfaid:part>3</pdfaid:part>')
        expect(text).toContain('/AFRelationship/Alternative')
        expect(text).toContain(
            '<fx:DocumentFileName>factur-x.xml</fx:DocumentFileName>',
        )
    })

    test('the ZUGFeRD recipe has a page with a logo and one of its own', async () => {
        const module = 'recipes/zugferd-own-layout.tsx'
        const invoice = createInvoice({
            ...recipeOrder,
            lines: [{ name: 'Hosting', quantity: 1, unitPrice: 9 }],
        })
        const withLogo = exported<(value: Invoice) => PdfElement>(
            module,
            'invoiceWithLogo',
        )(invoice)
        const own = jsx(
            exported<(props: { invoice: Invoice }) => PdfElement>(
                module,
                'OwnInvoice',
            ),
            { invoice },
        )
        for (const element of [withLogo, own]) {
            // eslint-disable-next-line no-await-in-loop -- One after another.
            const result = await renderDetailed(element)
            expect(result.pageCount).toBe(1)
            expect(result.warnings).toEqual([])
        }
    })

    test('the ZUGFeRD recipe shows the text of a direct debit', () => {
        const collectedInvoice = exported<
            (order: Omit<InvoiceInput, 'payment'>) => Invoice
        >('recipes/zugferd-direct-debit.ts', 'collectedInvoice')
        const invoice = collectedInvoice({
            ...recipeOrder,
            lines: [
                { name: 'Hosting', quantity: 1, unit: 'month', unitPrice: 9 },
            ],
        })
        const shown = paymentLines({ invoice, locale: 'de-DE' })
        expect(read('docs/recipes/zugferd.md')).toContain(
            `\n\`\`\`text\n${shown.join('\n')}\n\`\`\`\n`,
        )
        expect(invoiceToXml(invoice, { format: 'factur-x' })).toContain(
            '<ram:IBANID>DE02120300000000202051<',
        )
    })

    test('the ZUGFeRD recipe writes a delivery to another EU country', () => {
        const euDelivery = exported<
            (order: Omit<InvoiceInput, 'buyer' | 'tax'>) => Invoice
        >('recipes/zugferd-eu-delivery.ts', 'euDelivery')
        const invoice = euDelivery({
            ...recipeOrder,
            lines: [{ name: 'Solar', quantity: 1, unitPrice: 9 }],
        })
        expect(invoiceToXml(invoice, { format: 'factur-x' })).toContain(
            '<ram:ExemptionReasonCode>VATEX-EU-IC<',
        )
        const recipe = read('docs/recipes/zugferd.md')
        for (const locale of ['de-DE', 'en'])
            for (const note of noteLines({ invoice, locale }))
                expect(recipe).toContain(`"${note}"`)
    })

    test('the ZUGFeRD recipe cancels and corrects an invoice', () => {
        const module = 'recipes/zugferd-correction.ts'
        const creditNoteOf = exported<
            (invoice: Invoice, number: string, issueDate: string) => Invoice
        >(module, 'creditNoteOf')
        const correctionOf = exported<
            (invoice: Invoice, changes: Partial<InvoiceInput>) => Invoice
        >(module, 'correctionOf')
        const line = {
            name: 'Einrichtung Firewall',
            quantity: 3,
            unit: 'hour',
            unitPrice: 85,
        } as const
        const invoice = createInvoice({
            ...recipeOrder,
            number: 'RE-2026-0042',
            lines: [line],
            prepaidAmount: 50,
        })

        const credit = creditNoteOf(invoice, 'GS-2026-0007', '2026-12-10')
        expect(credit.totals.payableAmount).toBe(invoice.totals.taxInclusive)
        const correction = correctionOf(invoice, {
            number: 'RE-2026-0051',
            issueDate: '2026-12-10',
            lines: [{ ...line, quantity: 2 }],
        })
        expect(correction.totals.lineNetAmount).toBe('170.00')

        const recipe = read('docs/recipes/zugferd.md')
        const code = { [credit.number]: '381', [correction.number]: '384' }
        for (const document of [credit, correction]) {
            const xml = invoiceToXml(document, { format: 'factur-x' })
            expect(xml).toContain(`>${code[document.number]}</ram:TypeCode>`)
            const shown = { invoice: document, locale: 'de-DE' }
            const [reference] = referenceLines(shown)
            const [title] = titleText(shown)!.split(' ')
            expect(recipe).toContain(`"${reference}"`)
            expect(recipe).toContain(`| ${title}`)
        }
    })

    test('the ZUGFeRD recipe shows the rows of an invoice with a down payment', () => {
        const finalInvoice = exported<
            (order: Omit<InvoiceInput, 'lines'>) => Invoice
        >('recipes/zugferd-down-payment.ts', 'finalInvoice')
        const invoice = finalInvoice(recipeOrder)
        expect(invoiceToXml(invoice, { format: 'factur-x' })).toContain(
            '<ram:TotalPrepaidAmount>50.00<',
        )
        const recipe = read('docs/recipes/zugferd.md')
        const shown = { invoice, locale: 'de-DE' }
        const rows = totalsTable(shown, {}).data
        const table = rows.map(
            ({ label, amount }) =>
                `| ${label.padEnd(16)} | ${amount.padEnd(8)} |`,
        )
        const [line] = lineTable(shown, {}).data
        const [, discount] = line!.name.split('\n')
        const text = [table.join('\n'), `"${discount}"`, line!.netAmount]
        for (const part of text)
            expect(recipe).toContain(part.replaceAll('\u00a0', ' '))
    })

    test('the ZUGFeRD recipe reads and validates an uploaded invoice', async () => {
        const readForm = exported<(form: FormData) => Promise<object>>(
            'recipes/zugferd-upload.ts',
            'readUpload',
        )
        function readUpload(file: File): Promise<object> {
            const form = new FormData()
            form.set('invoice', file)
            return readForm(form)
        }
        const { pdf } = cleanResult('recipes/zugferd.tsx')
        const recipe = read('docs/recipes/zugferd.md')
        const shown = await readUpload(new File([pdf], 'invoice.pdf'))
        expect(shown).toEqual({
            number: 'RE-2026-0042',
            seller: 'Muster IT GmbH',
            amount: '838.95',
            currency: 'EUR',
            valid: true,
            errors: [],
            message: undefined,
        })
        for (const value of Object.values(shown).slice(0, 4))
            expect(recipe).toContain(`, // '${value}'\n`)

        const xml = new TextDecoder().decode((await getInvoiceFile(pdf))?.xml)
        const broken = xml.replace(
            '<ram:ID>RE-2026-0042</ram:ID>',
            '<ram:ID></ram:ID>',
        )
        expect(await readUpload(new File([broken], 'invoice.xml'))).toEqual(
            expect.objectContaining({
                valid: false,
                errors: expect.arrayContaining([
                    expect.stringMatching(/^BR-02: /),
                ]),
            }),
        )
        const other = await render({ pages: [{}] })
        expect(await readUpload(new File([other], 'letter.pdf'))).toEqual({
            message: 'The PDF contains no electronic invoice',
        })
        expect(await readForm(new FormData())).toEqual({
            message: 'Choose a file',
        })
    })

    test('the guide opens a received invoice', async () => {
        const readInvoice = exported<
            (file: File) => Promise<{ readonly pdf: PdfBytes }>
        >('usage/received-invoice.ts', 'readInvoice')
        const { pdf } = cleanResult('recipes/zugferd.tsx')
        const received = await readInvoice(new File([pdf], 'invoice.pdf'))
        expect(received).toMatchObject({
            number: 'RE-2026-0042',
            total: '838.95',
            valid: true,
            errors: [],
            report: { status: 'valid' },
        })
        expect(pdfText(received.pdf)).toContain('/Title(Rechnung RE-2026-0042)')
    })

    test('the ZUGFeRD recipe renders invoice XML as a PDF without the XML', async () => {
        const pdf = exported<PdfBytes>('recipes/zugferd-xml-view.ts', 'pdf')
        expect(isPdf(pdf)).toBe(true)
        expect(
            Buffer.compare(readFileSync(join(workspace, 'xrechnung.pdf')), pdf),
        ).toBe(0)
        expect(pdfText(pdf)).toContain('/Title(Gutschrift CN-2026-0099)')
        expect(await getInvoiceFile(pdf)).toBeUndefined()
    })

    test('the ZUGFeRD recipe validates the XML in a PDF', async () => {
        const validatePdfInvoice = exported<
            (pdf: Uint8Array) => Promise<XmlInvoiceValidation | undefined>
        >('recipes/zugferd-steps.ts', 'validatePdfInvoice')
        const { pdf } = cleanResult('recipes/zugferd.tsx')
        expect(await validatePdfInvoice(pdf)).toMatchObject({ status: 'valid' })
        const other = await render({ pages: [{}] })
        expect(await validatePdfInvoice(other)).toBeUndefined()
    })

    test('the ZUGFeRD recipe stores the validation report of an uploaded PDF or XML invoice', async () => {
        const storeInvoiceReport = exported<
            (
                upload: File,
                path: string,
            ) => Promise<XmlInvoiceReport | undefined>
        >('recipes/zugferd-report.ts', 'storeInvoiceReport')
        const pdf = cleanResult('recipes/zugferd.tsx').pdf
        const path = join(workspace, 'invoice-report.json')
        const report = await storeInvoiceReport(
            new File([pdf], 'RE-2026-0042.pdf'),
            path,
        )
        const invoice = await getInvoiceFile(pdf)
        expect(report).toMatchObject({
            format: 'rentnerpdf-invoice-validation',
            file: {
                name: invoice!.name,
                size: invoice!.xml.byteLength,
                sha256: sha256(invoice!.xml),
            },
            status: 'valid',
            profile: 'EN 16931',
            errors: 0,
        })
        expect(readFileSync(path, 'utf8')).toBe(
            `${JSON.stringify(report, null, 2)}\n`,
        )

        const [, xml] = exampleInvoices('nextjs')
        expect(
            await storeInvoiceReport(new File([xml], 'xrechnung.xml'), path),
        ).toMatchObject({
            file: { name: 'xrechnung.xml', sha256: sha256(xml) },
            status: 'valid',
            syntax: 'ubl-invoice',
            profile: 'XRECHNUNG',
        })
        expect(
            await storeInvoiceReport(
                new File([await render({ pages: [{}] })], 'letter.pdf'),
                path,
            ),
        ).toBeUndefined()
    })

    test('the example apps open the same valid Factur-X PDF and XRechnung', async () => {
        const [pdf, xml] = exampleInvoices('nextjs')
        expect(exampleInvoices('tanstack-start')).toEqual([pdf, xml])
        const embedded = await getInvoiceFile(pdf)
        expect(embedded?.name).toBe('factur-x.xml')
        const [inPdf, alone] = await Promise.all(
            [embedded!.xml, xml].map((source) => validateXmlInvoice(source)),
        )
        expect(inPdf).toMatchObject({
            status: 'valid',
            profile: 'EN 16931',
            findings: [],
        })
        expect(alone).toMatchObject({
            status: 'valid',
            profile: 'XRECHNUNG',
            findings: [],
        })
    })

    test('the Express, Fastify and Hono handlers send the same PDF', async () => {
        const handlers = exported<Handler[]>(
            'recipes/node-and-bun/frameworks.tsx',
            'handlers',
        )
        const bodies: Uint8Array[] = []
        const contentTypes: string[] = []
        const reply: Reply = {
            type: (contentType) => {
                contentTypes.push(contentType)
                return reply
            },
            send: (body) => {
                bodies.push(body)
                return reply
            },
        }
        const context: Context = {
            req: { raw: new Request('http://localhost/invoice.pdf') },
        }
        const answers = await Promise.all(
            handlers.map((handler) => handler(context, reply)),
        )
        // Hono's handler returns its answer instead of calling the reply.
        const response = answers.at(-1) as Response
        contentTypes.push(response.headers.get('content-type') ?? '')
        bodies.push(await response.bytes())
        expect(contentTypes).toEqual(Array(3).fill('application/pdf'))
        const [first, ...others] = bodies
        if (first === undefined) throw new Error('no handler sent a body')
        expect(isPdf(first)).toBe(true)
        expect(pageCount(first)).toBe(1)
        expect(others).toEqual([first, first])
    })
})
