import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import {
    checkBuild,
    engineFiles,
    guardCases,
    guardHtml,
    parseBrowserOptions,
} from '../scripts/browser-smoke.ts'

test('parses options with both browsers by default', () => {
    expect(parseBrowserOptions([])).toEqual({
        index: resolve('packages/index.json'),
        browsers: ['chromium', 'firefox'],
        installBrowsers: false,
        withDependencies: false,
    })
    expect(
        parseBrowserOptions([
            '--index',
            'out/index.json',
            '--browser',
            'firefox',
            '--install-browsers',
            '--with-deps',
            '--artifacts',
            'results',
        ]),
    ).toEqual({
        index: resolve('out/index.json'),
        browsers: ['firefox'],
        installBrowsers: true,
        withDependencies: true,
        artifacts: resolve('results'),
    })
    expect(() => parseBrowserOptions(['--browser', 'webkit'])).toThrow(
        'Unsupported --browser',
    )
})

test('guard pages load their script and each case names its error', () => {
    expect(guardHtml).toContain('src="/src/guard/main.tsx"')
    expect(guardCases.map((guard) => guard.name)).toEqual([
        'renderToPdf() next to usePdf() in the React entry',
        'createEngine() from the package root',
        '@rentnerkev/pdf/node',
    ])
    for (const guard of guardCases) {
        expect(guard.source).toContain("from '@rentnerkev/pdf")
        expect(guard.error).not.toBe('')
    }
})

const viewerModules = [
    'rentnerpdf_viewer-test.wasm',
    'rentnerpdf_viewer_layout-test.wasm',
    'rentnerpdf_viewer_images-test.wasm',
    'rentnerpdf_viewer_security-test.wasm',
    'rentnerpdf_viewer_writer-test.wasm',
]

/** The names of the engine files in a build output. */
const engineAssets = engineFiles.map(
    ([name, extension]) => `${name}-test.${extension}`,
)

/** A build output with the given scripts and engine files. */
function build(
    scripts: Record<string, string>,
    assets: readonly string[] = engineAssets,
): { dist: string; remove: () => void } {
    const dist = mkdtempSync(join(tmpdir(), 'rentnerpdf-dist-'))
    mkdirSync(join(dist, 'assets'))
    for (const [name, text] of Object.entries(scripts))
        writeFileSync(join(dist, 'assets', name), text)
    for (const name of [...viewerModules, ...assets])
        writeFileSync(join(dist, 'assets', name), '')
    writeFileSync(
        join(dist, 'assets/rentnerpdf_viewer-worker.js'),
        [
            'rpdf_viewer_open; NotoSans; /assets/rentnerpdf_invoice-test.wasm',
            'rentnerpdf_browser-test.wasm',
            ...viewerModules,
        ].join('; /assets/'),
    )
    return {
        dist,
        remove: () => rmSync(dist, { recursive: true, force: true }),
    }
}

/** The chunk that starts the worker of the package, with the files it names. */
const starter = [
    'rentnerpdf_worker-test.js',
    'wasm/pkg/rentnerpdf_worker.js',
    'rentnerpdf_browser-test.wasm',
    'rentnerpdf_dictionary_thai-test.bin',
    'wasm/pkg/rentnerpdf_dictionary_lao.bin',
    'NotoSans-Bold-test.ttf',
    'fonts/NotoSans-BoldItalic.ttf',
].join()

test('requires a separate viewer worker pointing to its bundled WASM', () => {
    const output = build({
        'index-a1.js': 'usePdf()',
        'client-d4.js': starter,
        // `@rentnerkev/pdf/wasm-binary?url` for `wasmModule`.
        'checks-c3.js': 'const url = "/assets/rentnerpdf_wasm_bg-DEQ_z1b.wasm"',
        'pdf.worker-b2.js': 'import("rentnerpdf_wasm-test.js")',
    })
    try {
        expect(() => checkBuild(output.dist)).not.toThrow()
        for (const [name, budget] of [
            ['rentnerpdf_browser', 4352],
            ['rentnerpdf_viewer', 1120],
            ['rentnerpdf_viewer_images', 640],
            ['rentnerpdf_viewer_security', 240],
            ['rentnerpdf_viewer_writer', 1088],
        ] as const) {
            const module = join(output.dist, `assets/${name}-test.wasm`)
            writeFileSync(module, new Uint8Array(budget * 1024 + 1))
            expect(() => checkBuild(output.dist)).toThrow(
                `${name}.wasm exceeds its ${budget} KiB WASM budget`,
            )
            writeFileSync(module, '')
        }
        const invoiceReader = join(
            output.dist,
            'assets/rentnerpdf_invoice-test.wasm',
        )
        writeFileSync(invoiceReader, new Uint8Array(384 * 1024 + 1))
        expect(() => checkBuild(output.dist)).toThrow('384 KiB WASM budget')
        rmSync(invoiceReader)
        expect(() => checkBuild(output.dist)).toThrow(
            'Expected one copy of rentnerpdf_invoice.wasm in the build, found none',
        )
        writeFileSync(invoiceReader, '')
        const worker = join(output.dist, 'assets/rentnerpdf_viewer-worker.js')
        // The worker reads invoice XML for pages that cannot.
        writeFileSync(
            worker,
            [
                'rpdf_viewer_open',
                'rentnerpdf_browser-test.wasm',
                ...viewerModules,
            ].join('; /assets/'),
        )
        expect(() => checkBuild(output.dist)).toThrow(
            'does not use the bundled WASM',
        )
        writeFileSync(worker, 'rpdf_viewer_open')
        expect(() => checkBuild(output.dist)).toThrow(
            'does not use the bundled WASM',
        )
        // The engine of servers is not the one that the viewer uses.
        writeFileSync(
            worker,
            [
                'rpdf_viewer_open; /assets/rentnerpdf_invoice-test.wasm',
                '/assets/rentnerpdf_wasm_bg-test.wasm',
                ...viewerModules,
            ].join('; /assets/'),
        )
        expect(() => checkBuild(output.dist)).toThrow(
            'does not use the bundled WASM',
        )
        for (const name of viewerModules) {
            rmSync(join(output.dist, 'assets', name))
            expect(() => checkBuild(output.dist)).toThrow(
                'bundled viewer worker',
            )
            writeFileSync(join(output.dist, 'assets', name), '')
        }
    } finally {
        output.remove()
    }
})

const worker = 'import("rentnerpdf_wasm-test.js")'

test('rejects engine code in a page, a worker without the engine and missing or doubled files', () => {
    const cases: [Record<string, string>, readonly string[], string][] = [
        [
            {
                'index-a1.js': 'class NativeEngine {}',
                'client-d4.js': starter,
                'pdf.worker-b2.js': worker,
            },
            engineAssets,
            'assets/index-a1.js: NativeEngine',
        ],
        [
            // Also in the chunk that starts the worker.
            {
                'client-d4.js': `${starter}; import("rentnerpdf_wasm-test.js")`,
                'pdf.worker-b2.js': worker,
            },
            engineAssets,
            'assets/client-d4.js: rentnerpdf_wasm',
        ],
        [
            // The worker of the package has the smaller engine.
            {
                'client-d4.js': `${starter}; "rentnerpdf_wasm_bg-test.wasm"`,
                'pdf.worker-b2.js': worker,
            },
            engineAssets,
            'assets/client-d4.js: rentnerpdf_wasm',
        ],
        // The page may start the worker, but not load its code.
        ...[
            'import"./rentnerpdf_worker-test.js"',
            'import{a}from"./rentnerpdf_worker-test.js"',
            'export * from "./rentnerpdf_worker-test.js"',
            'import(`./rentnerpdf_worker-test.js`)',
        ].map((code): (typeof cases)[number] => [
            {
                'client-d4.js': `${starter}; ${code}`,
                'pdf.worker-b2.js': worker,
            },
            engineAssets,
            'The page bundles import the worker of the package:\nassets/client-d4.js',
        ]),
        [
            {
                'index-a1.js': 'const font = "NotoSans-Bold-test.ttf"',
                'client-d4.js': starter,
                'pdf.worker-b2.js': worker,
            },
            engineAssets,
            'assets/index-a1.js: NotoSans',
        ],
        [
            { 'index-a1.js': 'usePdf()', 'pdf.worker-b2.js': worker },
            engineAssets,
            'Expected one chunk that starts the worker of the package, found none',
        ],
        [
            { 'index-a1.js': 'usePdf()' },
            engineAssets,
            'one render worker chunk',
        ],
        [
            { 'client-d4.js': starter, 'pdf.worker-b2.js': 'serve()' },
            engineAssets,
            'does not load the WebAssembly engine',
        ],
        [
            { 'index-a1.js': 'usePdf()', 'pdf.worker-b2.js': worker },
            engineAssets.slice(1),
            'Expected one copy of rentnerpdf_wasm.js in the build, found none',
        ],
        [
            { 'index-a1.js': 'usePdf()', 'pdf.worker-b2.js': worker },
            [...engineAssets, 'NotoSans-Bold-copy.ttf'],
            'Expected one copy of NotoSans-Bold.ttf in the build, found',
        ],
    ]
    for (const [scripts, assets, message] of cases) {
        const output = build(scripts, assets)
        try {
            expect(() => checkBuild(output.dist)).toThrow(message)
        } finally {
            output.remove()
        }
    }
})

test('rejects native package imports and addon assets in the browser build', () => {
    const output = build({
        'index-a1.js': 'usePdf()',
        'pdf.worker-b2.js': worker,
    })
    try {
        const script = join(output.dist, 'assets/pdf.worker-b2.js')
        writeFileSync(
            script,
            `${worker}; require("@rentnerkev/pdf-linux-x64-gnu")`,
        )
        expect(() => checkBuild(output.dist)).toThrow('assets/pdf.worker-b2.js')
        writeFileSync(script, worker)
        writeFileSync(join(output.dist, 'addon.node'), '')
        expect(() => checkBuild(output.dist)).toThrow('addon.node')
    } finally {
        output.remove()
    }
})
