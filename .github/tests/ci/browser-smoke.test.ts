import { expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import {
    checkBuild,
    guardCases,
    guardHtml,
    parseBrowserOptions,
} from '../../scripts/ci/browser-smoke.ts'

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

/** A build output with the given scripts and engine files. */
const build = (
    scripts: Record<string, string>,
    engineFiles = true,
): { dist: string; remove: () => void } => {
    const dist = mkdtempSync(join(tmpdir(), 'rentnerpdf-dist-'))
    mkdirSync(join(dist, 'assets'))
    for (const [name, text] of Object.entries(scripts))
        writeFileSync(join(dist, 'assets', name), text)
    if (engineFiles) {
        mkdirSync(join(dist, 'rentnerpdf/wasm/pkg'), { recursive: true })
        mkdirSync(join(dist, 'rentnerpdf/fonts'), { recursive: true })
        for (const path of [
            'rentnerpdf/wasm/pkg/rentnerpdf_wasm.js',
            'rentnerpdf/wasm/pkg/rentnerpdf_wasm_bg.wasm',
            'rentnerpdf/wasm/pkg/rentnerpdf_viewer.js',
            'rentnerpdf/wasm/pkg/rentnerpdf_viewer.wasm',
            'rentnerpdf/wasm/pkg/rentnerpdf_viewer_layout.wasm',
            'rentnerpdf/wasm/pkg/rentnerpdf_invoice.wasm',
            'rentnerpdf/fonts/NotoSans-Regular.ttf',
            'assets/rentnerpdf_viewer-test.wasm',
            'assets/rentnerpdf_viewer_layout-test.wasm',
            'assets/rentnerpdf_invoice-test.wasm',
        ])
            writeFileSync(join(dist, path), '')
        writeFileSync(
            join(dist, 'assets/rentnerpdf_viewer-worker.js'),
            'rpdf_viewer_open; NotoSans; /assets/rentnerpdf_viewer-test.wasm; /assets/rentnerpdf_viewer_layout-test.wasm; /assets/rentnerpdf_invoice-test.wasm',
        )
    }
    return {
        dist,
        remove: () => rmSync(dist, { recursive: true, force: true }),
    }
}

test('requires a separate viewer worker pointing to its bundled WASM', () => {
    const output = build({
        'index-a1.js': 'usePdf()',
        // `@rentnerkev/pdf/wasm-binary?url` for `wasmModule`.
        'checks-c3.js': 'const url = "/assets/rentnerpdf_wasm_bg-DEQ_z1b.wasm"',
        'pdf.worker-b2.js': 'import("/rentnerpdf/wasm/pkg/rentnerpdf_wasm.js")',
    })
    try {
        expect(() => checkBuild(output.dist)).not.toThrow()
        const pdfEngine = join(
            output.dist,
            'assets/rentnerpdf_viewer-test.wasm',
        )
        writeFileSync(pdfEngine, new Uint8Array(2 * 1024 * 1024 + 1))
        expect(() => checkBuild(output.dist)).toThrow('2 MiB WASM budget')
        writeFileSync(pdfEngine, '')
        const invoiceReader = join(
            output.dist,
            'assets/rentnerpdf_invoice-test.wasm',
        )
        writeFileSync(invoiceReader, new Uint8Array(256 * 1024 + 1))
        expect(() => checkBuild(output.dist)).toThrow('256 KiB WASM budget')
        rmSync(invoiceReader)
        expect(() => checkBuild(output.dist)).toThrow(
            'WASM file of the invoice reader',
        )
        writeFileSync(invoiceReader, '')
        const worker = join(output.dist, 'assets/rentnerpdf_viewer-worker.js')
        // The worker reads invoice XML for pages that cannot.
        writeFileSync(
            worker,
            'rpdf_viewer_open; /assets/rentnerpdf_viewer-test.wasm; /assets/rentnerpdf_viewer_layout-test.wasm',
        )
        expect(() => checkBuild(output.dist)).toThrow(
            'does not use the bundled WASM',
        )
        writeFileSync(worker, 'rpdf_viewer_open')
        expect(() => checkBuild(output.dist)).toThrow(
            'does not use the bundled WASM',
        )
        rmSync(join(output.dist, 'assets/rentnerpdf_viewer-test.wasm'))
        expect(() => checkBuild(output.dist)).toThrow('bundled viewer worker')
    } finally {
        output.remove()
    }
})

test('rejects engine code in a page, a worker without the engine and missing files', () => {
    const cases: [Record<string, string>, boolean, string][] = [
        [
            {
                'index-a1.js': 'class NativeEngine {}',
                'pdf.worker-b2.js': 'rentnerpdf_wasm',
            },
            true,
            'assets/index-a1.js: NativeEngine',
        ],
        [{ 'index-a1.js': 'usePdf()' }, true, 'one render worker chunk'],
        [
            { 'index-a1.js': 'usePdf()', 'pdf.worker-b2.js': 'serve()' },
            true,
            'does not load the WebAssembly engine',
        ],
        [
            {
                'index-a1.js': 'usePdf()',
                'pdf.worker-b2.js': 'rentnerpdf_wasm',
            },
            false,
            'lacks rentnerpdf/wasm/pkg/rentnerpdf_wasm.js',
        ],
    ]
    for (const [scripts, engineFiles, message] of cases) {
        const output = build(scripts, engineFiles)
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
        'pdf.worker-b2.js': 'rentnerpdf_wasm',
    })
    try {
        const worker = join(output.dist, 'assets/pdf.worker-b2.js')
        writeFileSync(
            worker,
            'rentnerpdf_wasm; require("@rentnerkev/pdf-linux-x64-gnu")',
        )
        expect(() => checkBuild(output.dist)).toThrow('assets/pdf.worker-b2.js')
        writeFileSync(worker, 'rentnerpdf_wasm')
        writeFileSync(join(output.dist, 'rentnerpdf/addon.node'), '')
        expect(() => checkBuild(output.dist)).toThrow('rentnerpdf/addon.node')
    } finally {
        output.remove()
    }
})
