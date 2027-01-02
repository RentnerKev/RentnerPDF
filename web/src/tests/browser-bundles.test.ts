import { expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { isBuiltin } from 'node:module'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const engineModules = [
    'native/loader',
    'native/host.cjs',
    'engine/backends/',
    'engine/default-fonts',
    'wasm/loader',
]
const defaultFontAsset = /NotoSans-[\w-]+\.ttf/

// Include the range client and password negotiation in both APIs. The UI
// also ships the thumbnail/outline panel, spread layout and editable widgets.
// 1.3.0: the page compiles the viewer engine while the worker script loads,
// and page text waits for the first painted frame.
// 1.3.1: documents as a source bring their own fonts and replace each other
// in place, and the shell is shared with the canvas preview. The sidebar
// selects, reorders and turns pages to export and merges them with other PDFs.
// An app can control the page, the zoom and the search. Readers can highlight
// text and add comments. Opened PDFs return the XML of an invoice, and the
// sidebar loads the tab for it on demand.
// 1.3.2: the worker of a document reads invoice XML for a page that cannot
// instantiate the invoice reader. PdfViewer also takes invoice XML as its
// source: it tells it from a PDF by the first bytes, which a URL source has
// to deliver before the engine starts, and reads it without a document. A
// worker of its own writes the PDF of such an invoice (+263 B for PdfViewer,
// 124,064 bytes). A page asks its worker for the engine module only where it
// may compile WebAssembly, which an empty module tells once (#392): +135 B,
// 47,349 bytes for openPdf and 124,199 for PdfViewer. The worker validates
// invoice XML as well, which a page asks for (#372): +6 B and +15 B, 47,355
// and 124,214 bytes. The tab names the report of a validation after the PDF,
// which PdfViewer passes to it (#377): +36 B, 124,250 bytes.
// 1.3.3: each text of the viewer has a key, by which another language replaces
// it, also single names of codes, and the messages follow a change of the
// language. The language tag is checked once (#426): +2,980 B, 127,230 bytes.
// The German texts are in no bundle that does not import them.
// The viewer takes over the worker and the first response that
// `preloadPdfViewer()` holds, and loads the module that writes changes before
// somebody saves them: +1,016 B for openPdf, 48,371 bytes, and +1,101 B for
// PdfViewer, 128,331 bytes.
// The viewer finds the parts of a PDF that its first page needs and requests
// them at once: +2,489 B for openPdf, 50,860 bytes, and +2,518 B for PdfViewer,
// 130,849 bytes. PdfViewer starts the engine with its first render and stops
// it if the file is XML: +467 B, 131,316 bytes.
// The buttons draw their icons, and the selects of the toolbar have a menu
// that an application can style: +4,866 B, 136,182 bytes.
// Work that ends soon keeps its worker when it is cancelled or in the way of a
// visible page: +331 B for openPdf, 51,525 bytes, and +339 B for
// PdfViewer, 136,521 bytes.
// 1.4.0: the invoice tab covers the pages of a narrow viewer and makes way for
// the page to show. The viewer keeps the tab meanwhile; what finds out about
// it comes with the tab: +279 B, 136,800 bytes.
// Named functions are declarations instead of arrow functions, here and in the
// budgets below. They minify to a few more characters, which compression takes
// away again: +748 B for openPdf, 52,275 bytes (19,022 with gzip, 17 fewer),
// and +1,572 B for PdfViewer, 138,382 bytes (49,817 with gzip, 301 more).
// `Header` and `Footer` inside a `Page` (#497), which the evaluation of JSX
// gives to the page: +1,488 B for openPdf, 53,808 bytes, and +1,522 B for
// PdfViewer, 139,983 bytes. A plain label for `totals` and `runningTotals`
// (#496): +197 B for both, 54,005 and 140,180 bytes. `data:` URLs as pictures
// and fonts (#499): +948 B for openPdf, 54,953 bytes, and +1,025 B for PdfViewer,
// 141,211 bytes. An error takes further mistakes of an invoice after its path
// (#505): +29 B for both, 54,982 and 141,240 bytes. Messages for React elements,
// components, promises and other values where an element belongs (#487): +553 B
// for openPdf, 55,535 bytes, and +558 B for PdfViewer, 141,798 bytes. The names
// of the properties of every component and the check of each element for others
// (#494): +2,329 B for openPdf, 57,864 bytes, and +2,390 B for PdfViewer,
// 144,188 bytes.
// What lays out `{ document }`, such as the evaluation of JSX, comes with the
// first source of that kind (#529). A viewer for PDFs reads the parts of the
// first page from memory and starts its worker and file with its first render:
// 28,082 bytes for openPdf and 114,656 bytes for PdfViewer.
// 1.5.0: the page, zoom and sidebar that a document asks for, also when their
// part of the file cannot be loaded (#553): 28,852 bytes for openPdf and about
// 117,100 bytes for PdfViewer.
// `onError` and the limit for wrong passwords (#582): about +490 B for openPdf,
// 29,380 bytes, and +510 B for PdfViewer, 117,700 bytes.
const viewerCoreBudget = 29 * 1024
const viewerBudget = 115.5 * 1024
// The canvas preview (1.3.1) and the parts of the viewer it shares, without
// its toolbar, search field, sidebar and the tools for comments.
// 1.3.2: pages keep whole device pixels and can fill the width beyond 100%,
// and the shared styles center custom toolbar icons. The shared shell shows
// invoice XML in place of the pages and holds the writer for its PDF (+52 B,
// 92,435 bytes).
// 1.3.3: the shared parts have the keys of their texts, and the shared code
// for the language merges it and checks its tag (#426): +1,452 B, 93,887
// bytes. The documents and comments it shares with the viewer announce changes
// to save: +226 B, 94,113 bytes. The shared styles have those of the selects:
// +1,202 B, 95,315 bytes. The document that both share keeps its worker:
// +228 B, 95,543 bytes.
// 1.4.0: the shared shell keeps a tab that makes way for the pages: +245 B,
// 95,788 bytes. Opacity layers only have the rows of their content (#421):
// +902 B, 96,690 bytes. Function declarations: +977 B, 97,667 bytes. What
// lays out the document is a chunk of its own (#529): 93,082 bytes. The engine
// of the page on demand (#530) and what shows a failed render (#532): +938 B,
// 94,020 bytes.
// 1.5.0: repeated images behind boxes (#551) and the shell that both share,
// which starts at the view of the document (#553): 96,690 bytes. The texts of
// notes (#552): about 97,200 bytes. What `<PdfPreview document>` loads with it
// (#587): about 97,800 bytes. An older document that waits for its data no longer
// holds up the newest one: +431 bytes.
const livePreviewBudget = 97 * 1024

/** What a bundle takes from React: the page or a render brings it. */
const reactModules = [
    'react',
    'react-dom',
    'react-dom/server.browser',
    'react-dom/static',
]

const selections = [
    {
        entry: 'index',
        symbol: 'Document',
        budget: 1024,
        excluded: [
            'engine/',
            'native/',
            'wasm/',
            'jsx/evaluate',
            'invoice/',
            'qr/',
        ],
    },
    {
        entry: 'index',
        symbol: 'QrCode',
        // 1.5.0: 13,783 bytes, of which 8.1 KB are the code (#548). Only
        // documents that use it load it. The names of the properties of form
        // fields (#549): 14,457 bytes. Those of lists and backgrounds (#550,
        // #551): 14,656 bytes. Lists with their items (#584): 15,150 bytes.
        // `eInvoice={invoice}` (#590): about +210 B, 15,510 bytes.
        budget: 15.5 * 1024,
        excluded: [
            ...engineModules,
            'jsx/evaluate',
            'invoice/payment-code',
            'invoice/presentation',
        ],
    },
    {
        entry: 'index',
        symbol: 'InvoiceDocument',
        // 1.5.0 (#590): the page of an invoice with its labels, the QR code
        // and the terms in two languages: about 39,000 bytes. What calculates,
        // validates and writes the invoice stays out.
        budget: 39.5 * 1024,
        excluded: [
            ...engineModules,
            'jsx/evaluate',
            'invoice/create-invoice',
            'invoice/validation',
            'invoice/cii',
        ],
    },
    {
        entry: 'index',
        symbol: 'TextField',
        // 1.5.0 (#549): 6,735 bytes. Notes (#552): 6,935 bytes. The labels,
        // groups of choices and messages for names from HTML (#578): about 9,600
        // bytes, which include the error class that an engine has anyway.
        // Lists with their items (#584): 9,799 bytes. `eInvoice={invoice}`
        // (#590): about +210 B, 10,160 bytes.
        budget: 10.25 * 1024,
        excluded: [
            ...engineModules,
            'jsx/evaluate',
            'invoice/payment-code',
            'invoice/presentation',
            'qr/',
        ],
    },
    {
        entry: 'react',
        symbol: 'usePdf',
        // 1.5.0: what renders React components comes with the first of them
        // (#586). It explains a document that never settles: 4,530 bytes.
        budget: 4.75 * 1024,
        excluded: [...engineModules, 'react/render', 'react/static'],
    },
    {
        entry: 'react',
        symbol: 'PdfDownload',
        budget: 3 * 1024,
        excluded: [
            ...engineModules,
            'react/render',
            'react/static',
            'react/Components/PdfViewer/PdfViewer.js',
        ],
    },
    {
        entry: 'viewer',
        symbol: 'PdfViewerProvider',
        budget: 2 * 1024,
        excluded: [
            ...engineModules,
            'viewer/',
            'react/Components/PdfViewer/PdfViewer.js',
        ],
    },
    {
        entry: 'viewer',
        symbol: 'viewerGerman',
        // 1.3.3: 15,006 bytes, of which 3.6 KB name the codes of invoices and
        // the fields they share with the PDF of an invoice.
        budget: 15 * 1024,
        excluded: [
            ...engineModules,
            'viewer/',
            'react/Components/PdfViewer/PdfViewer.js',
        ],
    },
    ...['viewer', 'viewer/core'].map((entry) => ({
        entry,
        // Part of the first bundle of an app, without the viewer.
        symbol: 'preloadPdfViewer',
        budget: 4 * 1024,
        excluded: [
            ...engineModules,
            'viewer/client',
            'viewer/source',
            'viewer/worker',
            'react/',
            'invoice/',
        ],
    })),
    {
        entry: 'viewer',
        symbol: 'openPdf',
        budget: viewerCoreBudget,
        excluded: [...engineModules, 'viewer/worker', 'react/', 'invoice/'],
    },
    {
        entry: 'viewer/core',
        symbol: 'openPdf',
        budget: viewerCoreBudget,
        excluded: [...engineModules, 'viewer/worker', 'react/', 'invoice/'],
    },
    {
        entry: 'viewer',
        symbol: 'default',
        budget: viewerBudget,
        excluded: [
            ...engineModules,
            'viewer/worker',
            'react/render',
            'react/static',
        ],
    },
    {
        entry: 'react',
        symbol: 'PdfViewer',
        budget: viewerBudget,
        excluded: [
            ...engineModules,
            'viewer/worker',
            'react/render',
            'react/static',
        ],
    },
    {
        entry: 'index',
        symbol: 'createWorkerEngine',
        // 1.4.0: `Header` and `Footer` (#497): +1,488 B, 42,413 bytes.
        // Labels of `totals` and `runningTotals` (#496): +197 B, 42,610
        // bytes. `data:` URLs (#499): +950 B, 43,559 bytes. Messages for
        // values that are no document (#487): +581 B, 44,140 bytes.
        // Warnings for unknown properties with a suggestion (#494):
        // +3,791 B, 47,931 bytes. `onWarning` and the warnings in the
        // console during development (#488): +844 B, 48,774 bytes.
        // The worker of the package: what starts it and the URLs of the
        // files that it loads (#530): +1,572 B, 50,346 bytes. Callbacks that
        // do not keep the input in memory (#529): +91 B, 50,457 bytes. 1.5.0:
        // form fields in the layout (#549): +901 B, 51,358 bytes. Lists and
        // images behind boxes (#550, #551): +1,024 B, 52,382 bytes. The boxes
        // of the layout and the start view (#554, #553): 52,771 bytes. Notes
        // (#552): +939 B, 53,710 bytes. Password protection with the checks of
        // its options (#547): about +3,800 B, 57,500 bytes. Unknown options
        // with a suggestion, fonts from a path and `browser` settings (#579,
        // #580): 62,397 bytes. Files from `file()` with their messages in
        // the browser (#581): about 63,790 bytes. Lists with their items
        // (#584): about 65,150 bytes. The markup of React components
        // (#586): 66,010 bytes. `issues` of an error (#592): about 66,460
        // bytes. 1.5.1: the URLs of the dictionaries (#617): about +570 B.
        budget: 65.75 * 1024,
        excluded: [...engineModules, 'worker/serve', 'invoice/'],
    },
    {
        entry: 'index',
        symbol: 'serveRenderWorker',
        // 1.2.1: the loader reads file: URLs and keeps the asset query,
        // and the WebAssembly engine keeps copies of the fonts.
        // 1.3.1: draw lists for the canvas preview, page export and merging.
        // 1.3.2: the embedded invoice XML of a PDF.
        // 1.4.0: function declarations: +266 B, 10,520 bytes. No more code
        // for WebAssembly files from before 1.2.0 (#537): -512 B, 10,162
        // bytes. 1.5.0: password protection (#547): +469 B, 10,631 bytes.
        // The markup of React components (#586): 11,061 bytes. 1.5.1:
        // renders that can start again (#617): about +60 B. The code that
        // loads the dictionaries stays in the worker of the package.
        budget: 11 * 1024,
        excluded: [
            'wasm/dictionaries',
            'jsx/evaluate',
            'engine/encode',
            'worker/client',
            'invoice/',
        ],
    },
    {
        entry: 'index',
        symbol: 'readXmlInvoice',
        // 1.3.2: the loader of the invoice reader, which is Rust in its own
        // WebAssembly module. 1.5.0: it takes an ArrayBuffer too and names
        // other input (#546): 4,139 bytes. It tells a PDF from broken XML
        // (#583): about 4,650 bytes.
        budget: 4.75 * 1024,
        excluded: [
            'engine/backend',
            'engine/default-fonts',
            'engine/encode',
            'native/',
            'wasm/',
            'jsx/',
            'components/',
            'viewer/',
            'react/',
        ],
    },
    {
        entry: 'index',
        symbol: 'validateXmlInvoice',
        // 1.3.2: the validation shares the loader of the invoice reader and
        // its WebAssembly module. 1.5.0: it tells a PDF from broken XML
        // (#583): about 4,490 bytes.
        budget: 4.5 * 1024,
        excluded: [
            'engine/backend',
            'engine/default-fonts',
            'engine/encode',
            'native/',
            'wasm/',
            'jsx/',
            'components/',
            'viewer/',
            'react/',
        ],
    },
    {
        entry: 'index',
        symbol: 'createXmlInvoiceReport',
        // 1.3.2: the report of a validation hashes its XML and needs
        // neither the reader nor its WebAssembly module: 3,191 bytes.
        budget: 4 * 1024,
        excluded: [
            'engine/',
            'native/',
            'wasm/',
            'jsx/',
            'components/',
            'viewer/',
            'react/',
            'invoice/wasm-invoice-reader',
            'invoice/xml-invoice-engine',
        ],
    },
    {
        entry: 'browser',
        symbol: 'openInvoice',
        // 1.5.0: the reader and the validation with their loader, the report
        // and the data of the invoice (#583): about 15,800 bytes. The engine
        // for PDFs and the page of `toPdf()` come when they are needed.
        budget: 15.75 * 1024,
        excluded: [
            'engine/backend',
            'engine/default-fonts',
            'engine/encode',
            'native/',
            'wasm/',
            'jsx/evaluate',
            'components/',
            'viewer/',
            'react/',
            'worker/',
        ],
    },
    {
        entry: 'index',
        symbol: 'rentnerPdfMergeConfig',
        budget: 1024,
        excluded: ['engine/', 'native/', 'wasm/', 'jsx/', 'components/'],
    },
    {
        entry: 'index',
        symbol: 'createEngine',
        // 1.1.0: signals also stop component evaluation; data tables take
        // element rows and custom cells.
        // Document hyphenation adds a copy of the options and exceptions.
        // Inline text adds nested runs and link aliases to JSX evaluation.
        // 1.2.1: the encoder checks numbers, data rows and text parts, with
        // the loader and WebAssembly engine changes of serveRenderWorker.
        // 1.3.1: `data-*` attributes and draw lists for the canvas preview,
        // page export and merging with the checks of their selections;
        // render progress with its throttle for the WebAssembly engine.
        // 1.3.2: the embedded invoice XML of a PDF.
        // 1.3.3: the native engine validates the XML of e-invoices on its
        // render threads (#418): +265 B, 50,688 bytes.
        // 1.4.0: function declarations: +1,204 B, 51,892 bytes. `Header` and
        // `Footer` inside a `Page` (#497): +1,488 B, 53,396 bytes. Labels
        // of `totals` and `runningTotals` (#496): +197 B, 53,593 bytes.
        // `data:` URLs (#499): +948 B, 54,541 bytes. Messages for values
        // that are no document (#487): +575 B, 55,116 bytes. Warnings for
        // unknown properties with a suggestion (#494): +3,739 B, 58,855
        // bytes. `onWarning` and the warnings in the console during
        // development (#488): +1,488 B, 60,343 bytes. Callbacks that do not
        // keep the input in memory (#529): +400 B, 60,743 bytes. No more code
        // for WebAssembly files from before 1.2.0 (#537): -509 B, 60,159
        // bytes. 1.5.0: form fields in the layout (#549): +1,029 B, 61,188
        // bytes. Lists and images behind boxes (#550, #551): +896 B, 62,084
        // bytes. The boxes of the layout and the start view (#554, #553):
        // 62,509 bytes. Notes (#552): +940 B, 63,449 bytes. Password
        // protection with the checks of its options (#547): about +4,350 B,
        // 67,800 bytes. More names of the properties of form fields (#578):
        // 68,403 bytes. Unknown options with a suggestion, fonts from a path
        // and `browser` settings (#579, #580): 72,660 bytes. Files
        // from `file()` (#581): 74,218 bytes. The names of the options of
        // `openInvoice()` (#583): 74,251 bytes. Lists with their items
        // (#584): 75,502 bytes. `issues` of an error (#592): about 75,930
        // bytes. 1.5.1: renders that can start again (#617): about +80 B.
        budget: 74.5 * 1024,
        excluded: [
            'native/host.cjs',
            'wasm/node-path',
            'wasm/dictionaries',
            'invoice/',
        ],
    },
]

for (const { entry, symbol, budget, excluded } of selections) {
    test(`bundles only the browser code needed for ${symbol} from ${entry}`, async () => {
        const entryPath = fileURLToPath(
            new URL(`../../../dist/${entry}.js`, import.meta.url),
        )
        const build = await Bun.build({
            entrypoints: ['selection.ts'],
            target: 'browser',
            format: 'esm',
            minify: true,
            external: reactModules,
            metafile: true,
            plugins: [
                {
                    name: 'browser selection',
                    setup(builder) {
                        builder.onResolve(
                            { filter: /^selection\.ts$/ },
                            ({ path }) => ({ path, namespace: 'fixture' }),
                        )
                        // Come with the first use of the tab, with the first
                        // document that the viewer lays out, with the first
                        // render of the page's own engine or of React
                        // components, and with the first PDF of a received
                        // invoice.
                        builder.onResolve(
                            {
                                filter: /\/(?:ViewerInvoice|layout-source|shared-engine|browser-render|received-invoice-pdf)\.js$/,
                            },
                            ({ path, kind }) =>
                                kind === 'dynamic-import'
                                    ? { path, external: true }
                                    : undefined,
                        )
                        builder.onLoad(
                            { filter: /.*/, namespace: 'fixture' },
                            () => ({
                                contents: `export { ${symbol} } from ${JSON.stringify(entryPath)}`,
                                loader: 'ts',
                            }),
                        )
                    },
                },
            ],
        })
        expect(build.success).toBe(true)
        const entryOutput = build.outputs.find(
            (output) => output.kind === 'entry-point',
        )
        const metadata: Bun.BuildMetafile | undefined = build.metafile
        if (entryOutput === undefined || metadata === undefined) {
            throw new Error('Expected a browser bundle and its metafile')
        }
        expect(build.outputs.map((output) => output.kind)).toEqual([
            'entry-point',
        ])
        expect(entryOutput.size).toBeLessThanOrEqual(budget)
        const inputs = new Set<string>()
        for (const output of Object.values(metadata.outputs)) {
            expect(output.exports).toEqual([symbol])
            expect(
                output.imports.filter(({ path }) => isBuiltin(path)),
            ).toEqual([])
            for (const [file, { bytesInOutput }] of Object.entries(
                output.inputs,
            )) {
                if (bytesInOutput > 0) inputs.add(file.replaceAll('\\', '/'))
            }
        }
        const bundled = [...inputs].filter((input) =>
            excluded.some((module) => input.includes(`dist/${module}`)),
        )
        expect(bundled).toEqual([])

        const code = await entryOutput.text()
        expect(code).not.toContain('react-dom/static')
        expect(code).not.toMatch(/node:(?:url|fs|module)|pathToFileURL/)
        expect(code).not.toMatch(/rentnerpdf\.(?:linux|win32)-[\w-]+\.node/)
        expect(code).not.toMatch(/@rentnerkev\/pdf-(?:linux|win32)-[\w-]+/)
        // Only an application that imports the German texts loads them.
        expect(code.includes('Seitenleiste')).toBe(symbol === 'viewerGerman')
        if (
            symbol === 'default' ||
            symbol === 'PdfViewer' ||
            symbol === 'openPdf' ||
            symbol === 'preloadPdfViewer'
        ) {
            expect(code).toContain('rentnerpdf_viewer.js')
        } else {
            expect(code).not.toContain('rentnerpdf_viewer')
        }
        // Only the page starts the worker of the package.
        expect(code.includes('rentnerpdf_worker.js')).toBe(
            symbol === 'createWorkerEngine',
        )
        if (
            symbol === 'serveRenderWorker' ||
            symbol === 'createEngine' ||
            symbol === 'createWorkerEngine'
        ) {
            // The worker of the package has the smaller engine, others the
            // one of `createEngine()`.
            expect(code.includes('rentnerpdf_browser.wasm')).toBe(
                symbol === 'createWorkerEngine',
            )
            expect(code.includes('rentnerpdf_wasm_bg.wasm')).toBe(
                symbol !== 'createWorkerEngine',
            )
            expect(code).toMatch(defaultFontAsset)
        } else {
            expect(code).not.toMatch(/rentnerpdf_(?:wasm_bg|browser)\.wasm/)
            expect(code).not.toMatch(defaultFontAsset)
        }
    })
}

/** Stands in for a `@vite-ignore` comment once comments are blanked. */
const viteIgnore = '__vite_ignore__'

/**
 * Vite's pattern for files it copies into client output: it emits each file
 * a client module names in `new URL('<literal>', import.meta.url)` while it
 * loads the module, even when tree shaking drops the code later (#111),
 * unless `@vite-ignore` precedes the literal.
 */
const assetReference =
    /\bnew\s+URL\s*\(\s*(__vite_ignore__\s*)?('[^']+'|"[^"]+"|`[^`]+`)\s*,\s*import\.meta\.url\s*(?:,\s*)?\)/g

/**
 * Blanks block comments, as Vite skips them, and marks `@vite-ignore`
 * comments with `viteIgnore`.
 */
function withoutComments(code: string): string {
    return code.replace(/\/\*[^]*?\*\//g, (comment) =>
        comment.includes('@vite-ignore') ? ` ${viteIgnore} ` : ' ',
    )
}

test('only the viewer requests automatic worker, WASM and font assets', () => {
    const dist = fileURLToPath(new URL('../../../dist/', import.meta.url))
    const copied = readdirSync(dist, { recursive: true, encoding: 'utf8' })
        .map((file) => file.replaceAll('\\', '/'))
        // The WebAssembly glue loads through a runtime URL that bundlers do
        // not follow; `/ai` reads files on the host and fails client builds.
        .filter(
            (file) =>
                file.endsWith('.js') &&
                !file.startsWith('wasm/pkg/') &&
                file !== 'ai.js',
        )
        .flatMap((file) =>
            [
                ...withoutComments(
                    readFileSync(join(dist, file), 'utf8'),
                ).matchAll(assetReference),
            ]
                .filter(([, ignored]) => ignored === undefined)
                .map(([, , literal]) => `${file}: ${literal}`),
        )
    expect(copied.toSorted()).toEqual(
        [
            "viewer/startup.js: '../wasm/pkg/rentnerpdf_viewer.js'",
            // The page compiles the engine while the worker script loads.
            "viewer/startup.js: '../wasm/pkg/rentnerpdf_viewer.wasm'",
            // And the writer, once there can be something to save.
            "viewer/startup.js: '../wasm/pkg/rentnerpdf_viewer_writer.wasm'",
            // The invoice tab reads the XML of a PDF on demand.
            "viewer/client.js: '../wasm/pkg/rentnerpdf_invoice.wasm'",
            "viewer/worker-assets.js: './rentnerpdf_viewer.wasm'",
            "viewer/worker-assets.js: './rentnerpdf_viewer_layout.wasm'",
            // For scans in these formats and for the first saved change.
            "viewer/worker-assets.js: './rentnerpdf_viewer_images.wasm'",
            // For the PDFs that a password protects.
            "viewer/worker-assets.js: './rentnerpdf_viewer_security.wasm'",
            "viewer/worker-assets.js: './rentnerpdf_viewer_writer.wasm'",
            // For the PDF of a layout, and the line breaks of some scripts.
            "viewer/worker-assets.js: './rentnerpdf_browser.wasm'",
            "viewer/worker-assets.js: './rentnerpdf_dictionary_thai.bin'",
            "viewer/worker-assets.js: './rentnerpdf_dictionary_lao.bin'",
            "viewer/worker-assets.js: './rentnerpdf_dictionary_khmer.bin'",
            "viewer/worker-assets.js: './rentnerpdf_dictionary_myanmar.bin'",
            // The worker reads for a page that cannot instantiate the reader.
            "viewer/worker-assets.js: './rentnerpdf_invoice.wasm'",
            "viewer/worker-assets.js: '../../fonts/NotoSans-Regular.ttf'",
            "viewer/worker-assets.js: '../../fonts/NotoSans-Bold.ttf'",
            "viewer/worker-assets.js: '../../fonts/NotoSans-Italic.ttf'",
            "viewer/worker-assets.js: '../../fonts/NotoSans-BoldItalic.ttf'",
            // Substitutes for standard fonts, fetched when a PDF uses them.
            "viewer/worker-assets.js: '../../fonts/FoxitSans.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSansBold.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSansItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSansBoldItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitFixed.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitFixedBold.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitFixedItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitFixedBoldItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSerif.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSerifBold.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSerifItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSerifBoldItalic.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitSymbol.pfb'",
            "viewer/worker-assets.js: '../../fonts/FoxitDingbats.pfb'",
        ].toSorted(),
    )
})

/** The chunks of a React entry that a browser build splits off. */
async function splitBuild(entry: string) {
    const build = await Bun.build({
        entrypoints: [
            fileURLToPath(
                new URL(`../../../dist/react/${entry}.js`, import.meta.url),
            ),
        ],
        target: 'browser',
        format: 'esm',
        minify: true,
        splitting: true,
        external: reactModules,
        metafile: true,
    })
    expect(build.success).toBe(true)
    const { outputs } = build.metafile!
    const sizes = new Map(
        build.outputs.map(({ path, size }) => [
            path.replace(/^\.\//, ''),
            size,
        ]),
    )
    /** The chunk of a module, by its path in `dist/react` or `folder`. */
    function chunkOf(module: string, folder = 'react'): string {
        const [path] = Object.entries(outputs).find(([, { inputs }]) =>
            Object.keys(inputs).some((input) =>
                input
                    .replaceAll('\\', '/')
                    .endsWith(`dist/${folder}/${module}.js`),
            ),
        )!
        return path.replace(/^\.\//, '')
    }
    /** The chunk and everything it imports at once. */
    function loadedWith(path: string, seen = new Set<string>()) {
        if (seen.has(path)) return seen
        seen.add(path)
        const output = outputs[path] ?? outputs[`./${path}`]
        for (const { path: next, kind } of output?.imports ?? [])
            if (kind === 'import-statement')
                loadedWith(next.replace(/^\.\//, ''), seen)
        return seen
    }
    function total(chunks: Iterable<string>): number {
        return [...chunks].reduce(
            (sum, chunk) => sum + (sizes.get(chunk) ?? 0),
            0,
        )
    }
    /** The modules with code in the chunks. */
    function modulesOf(chunks: Iterable<string>): string[] {
        return [...chunks].flatMap((chunk) =>
            Object.entries(
                (outputs[chunk] ?? outputs[`./${chunk}`])?.inputs ?? {},
            )
                .filter(([, { bytesInOutput }]) => bytesInOutput > 0)
                .map(([input]) => input.replaceAll('\\', '/')),
        )
    }
    return { chunkOf, loadedWith, total, modulesOf }
}

test('loads the canvas preview and the tools of PdfPreview on demand', async () => {
    const { chunkOf, loadedWith, total } = await splitBuild(
        'Components/PdfPreview/PdfPreview',
    )

    const entry = loadedWith(chunkOf('Components/PdfPreview/PdfPreview'))
    expect(total(entry)).toBeGreaterThan(1024)
    // 1.5.0: a `document` is a live preview, too (#587), so the entry no longer
    // holds `usePdf()`: 2,438 bytes instead of 6,163.
    expect(total(entry)).toBeLessThanOrEqual(2.5 * 1024)
    const preview = loadedWith(
        chunkOf('Components/PdfPreview/Components/LivePreview'),
    )
    expect(total(preview)).toBeGreaterThan(32 * 1024)
    expect(total(preview)).toBeLessThanOrEqual(livePreviewBudget)
    for (const tool of ['ViewerToolbar', 'ViewerSearchBar', 'ViewerSidebar'])
        expect(
            preview.has(chunkOf(`Components/PdfViewer/Components/${tool}`)),
        ).toBe(false)
    // Only a page that renders its document itself loads what does it.
    for (const module of [
        'browser-render',
        'Components/PdfPreview/Components/DocumentPreview',
    ])
        expect(preview.has(chunkOf(module))).toBe(false)
})

test('loads the engine of the page with the first render of usePdf()', async () => {
    const { chunkOf, loadedWith, modulesOf } = await splitBuild('Hooks/usePdf')
    const hook = loadedWith(chunkOf('Hooks/usePdf'))
    const engine = chunkOf('shared-engine', 'worker')
    expect(hook.has(engine)).toBe(false)
    expect(modulesOf(hook).join('\n')).not.toMatch(/dist\/(?:worker|wasm)\//)
    // The engine itself comes with the worker, never with the page.
    const loaded = modulesOf(loadedWith(engine)).join('\n')
    expect(loaded).toContain('dist/worker/package-worker.js')
    expect(loaded).not.toMatch(
        /dist\/(?:wasm\/loader|engine\/(?:backends|default-fonts)|worker\/serve)/,
    )
})

test('loads the renderer of React components with the first of them', async () => {
    const { chunkOf, loadedWith, modulesOf, total } =
        await splitBuild('Hooks/usePdf')
    const hook = loadedWith(chunkOf('Hooks/usePdf'))
    const renderer = loadedWith(chunkOf('browser-render'))
    expect(hook.has(chunkOf('browser-render'))).toBe(false)
    // Without React's own renderer. The engine stays in the worker.
    expect(total(renderer)).toBeLessThanOrEqual(36 * 1024)
    expect(modulesOf(renderer).join('\n')).not.toMatch(
        /dist\/(?:worker|wasm|engine\/(?:backends|default-fonts))/,
    )
})

test('loads the invoice tab of PdfViewer on demand', async () => {
    const { chunkOf, loadedWith, total } = await splitBuild(
        'Components/PdfViewer/PdfViewer',
    )
    const viewer = loadedWith(chunkOf('Components/PdfViewer/PdfViewer'))
    const tab = [
        ...loadedWith(chunkOf('Components/PdfViewer/Components/ViewerInvoice')),
    ].filter((chunk) => !viewer.has(chunk))
    expect(
        viewer.has(chunkOf('Components/PdfViewer/Components/ViewerInvoice')),
    ).toBe(false)
    expect(tab).toContain(chunkOf('Components/InvoiceView/InvoiceView'))
    // 1.3.2: the tab reads the invoice XML and shows the whole invoice with
    // its own styles. It also shows an XML source, with its own messages.
    // The comparison with the pages (#373) adds its section, which reads
    // the pages, and an XML source saves its invoice as a PDF (+1,079 B: the
    // action and its hook): 29,021 bytes in all. The tab validates the XML
    // it reads (#372) with the same copy of the reader and holds the result
    // (+902 B: the hook that validates, the task for the reader and the place
    // of the section): 29,961 bytes. It keeps the file and the name of the
    // PDF for the report of the validation (#377): +160 B, 30,121 bytes.
    // 1.3.3: a supporting document offers its embedded file (#427): +447 B
    // for the file in the model, the place of its button and its style,
    // 30,338 bytes. The 180 labels and sentences of the tab have keys for
    // another language, which also brings names of codes and the plural forms
    // of units (#426): +3,709 B, 34,047 bytes.
    // 1.4.0: the tab covers the pages of a narrow viewer, where it keeps the
    // focus on what is visible, and a table that does not fit scrolls in a
    // frame of its own, also with the keyboard: +1,706 B, 35,753 bytes.
    // Function declarations: +424 B, 36,177 bytes. The English names of units
    // have plural forms and are shared with the invoice components (#503):
    // +744 B, 36,921 bytes. The reader takes an ArrayBuffer too and names
    // other input (#546): 37,196 bytes. It says that a file is a PDF (#583):
    // 37,377 bytes.
    expect(total(tab)).toBeLessThanOrEqual(36.75 * 1024)
    // What cleans its name, decodes and saves it comes with the first
    // embedded file: 1,955 bytes. The keys of its three texts (#426): +143 B,
    // 2,098 bytes.
    const attachment = chunkOf(
        'Components/InvoiceView/Components/InvoiceAttachment',
    )
    expect(tab).not.toContain(attachment)
    expect(
        total(
            [...loadedWith(attachment)].filter(
                (chunk) => !viewer.has(chunk) && !tab.includes(chunk),
            ),
        ),
    ).toBeLessThanOrEqual(2 * 1024 + 128)
    // The section that shows the validation and its findings, 6,205 bytes,
    // comes with the first validation. It saves the report of the validation
    // (#377) with the report builder and its SHA-256, which the PDF of an XML
    // source shares: 9,940 bytes. 1.3.3: the keys of its texts and the parts
    // it did not check by their codes (#426): +651 B, 10,591 bytes.
    const validation = chunkOf(
        'Components/InvoiceView/Components/InvoiceValidation',
    )
    expect(tab).not.toContain(validation)
    expect(
        total(
            [...loadedWith(validation)].filter(
                (chunk) => !viewer.has(chunk) && !tab.includes(chunk),
            ),
        ),
    ).toBeLessThanOrEqual(10 * 1024 + 512)
    // The matching of the comparison, 17,733 bytes, comes while the tab
    // reads the pages. Amounts grouped with spaces or apostrophes as a
    // further reading and the due date after the date of a discount in its
    // cell: +746 B, 18,479 bytes. 1.3.3: the result does not depend on the
    // language, so the labels and sentences are functions of it (#426):
    // +787 B, 19,266 bytes.
    const matching = [
        ...loadedWith(chunkOf('Components/InvoiceView/invoice-comparison')),
    ].filter((chunk) => !viewer.has(chunk) && !tab.includes(chunk))
    expect(tab).not.toContain(
        chunkOf('Components/InvoiceView/invoice-comparison'),
    )
    expect(total(matching)).toBeGreaterThan(8 * 1024)
    expect(total(matching)).toBeLessThanOrEqual(19 * 1024)
})

test('loads the PDF view of an XML source with its first PDF', async () => {
    const { chunkOf, loadedWith, total, modulesOf } = await splitBuild(
        'Components/PdfViewer/PdfViewer',
    )
    const viewer = loadedWith(chunkOf('Components/PdfViewer/PdfViewer'))
    const tab = loadedWith(
        chunkOf('Components/PdfViewer/Components/ViewerInvoice'),
    )
    const layout = chunkOf('xml-invoice-layout', 'viewer')
    const view = [...loadedWith(layout)].filter((chunk) => !tab.has(chunk))
    expect(tab.has(layout)).toBe(false)
    expect(view).toContain(chunkOf('xml-invoice-document', 'invoice'))
    // The page lays out the view; the PDF engine stays in the worker.
    expect(
        modulesOf(loadedWith(layout)).filter((module) =>
            engineModules.some((engine) => module.includes(`dist/${engine}`)),
        ),
    ).toEqual([])
    expect(viewer.has(layout)).toBe(false)
    // 1.3.2: the invoice components and the labels of renderXmlInvoice().
    // 1.4.0: what they share with `{ document }` is no longer part of the
    // viewer (#529): 33,428 bytes.
    // 1.5.0: the rows of charges, allowances and prepaid amounts: 34,113 bytes.
    // The delivery address, references and item details: 34,864 bytes. The
    // preceding invoices and the text of a direct debit: 35,617 bytes. What
    // the code of a transfer shares with it, such as the check of a creditor
    // reference (#548): 36,028 bytes. The properties of form fields (#549):
    // 36,702 bytes. How a PDF opens (#553): 36,878 bytes. The properties of
    // lists and `InvoiceDocument` (#584, #590): about 37,450 bytes.
    expect(total(view)).toBeLessThanOrEqual(36.75 * 1024)
})
