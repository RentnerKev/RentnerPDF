import {
    copyFileSync,
    cpSync,
    mkdirSync,
    readFileSync,
    readdirSync,
    rmSync,
    statSync,
    writeFileSync,
} from 'node:fs'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { flagValues } from '../../../scripts/lib/args.ts'
import {
    installBrowsers,
    parseBrowserSelection,
    runPlaywright,
} from './lib/playwright.ts'
import { freePort, run, runCaptured } from '../../../scripts/lib/process.ts'
import { isMain } from '../../../scripts/lib/runtime.ts'
import type { BrowserSelection } from './lib/Types/playwright.types.ts'
import { clientLeaks, nativeImport } from './framework-smoke.ts'
import { installFixture, stagePackages } from './staged-fixture.ts'
import { outputFiles } from './traced-package.ts'

// Browser consumer check (#80): installs the staged package from the local
// registry into the Vite preview fixture (tests/e2e/fixtures/vite-preview)
// and checks that
// - the Vite plugin rejects client pages that keep server-only code
//   (`renderToPdf()` from the React entry, `createEngine()` from the root,
//   `@rentnerkev/pdf/node`),
// - the production build with `usePdf()`, `<PdfPreview>` and
//   `createWorkerEngine()` passes, its pages hold no engine code and its
//   render workers do, that of the package and one of the app, with the
//   engine files that the Vite plugin adds,
// - and the Playwright tests of the fixture pass in Chromium and Firefox
//   against `vite preview`: the worker engine, the React preview, the
//   viewer, and the live preview compared with the exported PDF. The engine
//   files are also tested with another `base`, in a build and in `vite dev`.

interface BrowserSmokeOptions extends BrowserSelection {
    index: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, 'tests/e2e/fixtures/vite-preview')
/** The color font the live preview page loads. */
const emojiFont = 'NotoColorEmoji-COLRv1-Subset.ttf'

export function parseBrowserOptions(
    args: readonly string[],
): BrowserSmokeOptions {
    return {
        index: resolve(flagValues(args, '--index')[0] ?? 'packages/index.json'),
        ...parseBrowserSelection(args),
    }
}

/** A client page the Vite plugin must reject, and the error that names it. */
interface GuardCase {
    readonly name: string
    readonly source: string
    readonly error: string
}

/** The page the guard cases write; its script is `src/guard/main.tsx`. */
export const guardHtml = `<!doctype html>
<html lang="en">
    <body>
        <script type="module" src="/src/guard/main.tsx"></script>
    </body>
</html>
`

const engineError = 'src/guard/main.tsx imports the RentnerPDF engine'

export const guardCases: readonly GuardCase[] = [
    {
        name: 'renderToPdf() next to usePdf() in the React entry',
        source: `import { Document, Page, renderToPdf, Text } from '@rentnerkev/pdf/react'

// Written by the browser consumer check: the client build must reject this page.
export async function renderOnThePage() {
    const pdf = await renderToPdf(
        <Document>
            <Page>
                <Text>On the page</Text>
            </Page>
        </Document>,
    )
    document.body.dataset.bytes = String(pdf.byteLength)
}

document.body.addEventListener('click', renderOnThePage)
`,
        error: engineError,
    },
    {
        name: 'createEngine() from the package root',
        source: `import { createEngine } from '@rentnerkev/pdf'

// Written by the browser consumer check: the client build must reject this page.
export async function renderOnThePage() {
    const engine = await createEngine({ backend: 'wasm' })
    await engine.close()
}

document.body.addEventListener('click', renderOnThePage)
`,
        error: engineError,
    },
    {
        name: '@rentnerkev/pdf/node',
        source: `import { themeFromCssFile } from '@rentnerkev/pdf/node'

// Written by the browser consumer check: the client build must reject this page.
document.body.addEventListener('click', () => themeFromCssFile('app.css'))
`,
        error: 'imports @rentnerkev/pdf/node into a client bundle',
    },
]

/** Builds the project with each guard page; every build must fail. */
async function checkClientGuard(
    project: string,
    vite: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    const page = join(project, 'guard.html')
    const sources = join(project, 'src/guard')
    try {
        writeFileSync(page, guardHtml)
        mkdirSync(sources, { recursive: true })
        for (const guard of guardCases) {
            writeFileSync(join(sources, 'main.tsx'), guard.source)
            // eslint-disable-next-line no-await-in-loop -- one build at a time
            const { code, output } = await runCaptured(
                'node',
                [vite, 'build'],
                project,
                env,
            )
            if (code === 0)
                throw new Error(
                    `The client build with ${guard.name} succeeded; the Vite plugin must reject it`,
                )
            if (!output.includes(guard.error))
                throw new Error(
                    `The client build with ${guard.name} failed without the expected error ("${guard.error}")`,
                )
            console.log(`ok: the client build rejects ${guard.name}`)
        }
    } finally {
        rmSync(page, { force: true })
        rmSync(sources, { recursive: true, force: true })
    }
}

/**
 * The URL of the module `@rentnerkev/pdf/wasm-binary?url` emits: a page
 * may name it for `wasmModule` without holding engine code.
 */
const wasmAssetUrl = /rentnerpdf_wasm_bg-[\w-]+\.wasm/g

/**
 * Raw bytes of `rentnerpdf_invoice.wasm`, which pages load on first use:
 * the reader and the validation of invoice XML in one module, so that the
 * viewer, which shows both, loads the reader once.
 */
const invoiceWasmBudget = 384 * 1024

/**
 * Raw bytes of the modules of the viewer: the reader, which every PDF needs
 * for its first page, and those that load on demand.
 */
const viewerWasmBudgets = {
    rentnerpdf_viewer: 1120 * 1024,
    rentnerpdf_viewer_images: 640 * 1024,
    rentnerpdf_viewer_security: 240 * 1024,
    rentnerpdf_viewer_writer: 1088 * 1024,
} as const

/**
 * Raw bytes of the engine that a page downloads to render, about 30 % of
 * which are left with Brotli. A new part that few documents need belongs in
 * a file of its own, like the dictionaries.
 */
const browserWasmBudget = 4352 * 1024

/**
 * The files that the render engine and the invoice reader load at run time.
 * The viewer uses some of them as well.
 */
export const engineFiles = [
    ['rentnerpdf_wasm', 'js'],
    ['rentnerpdf_worker', 'js'],
    ['rentnerpdf_wasm_bg', 'wasm'],
    ['rentnerpdf_browser', 'wasm'],
    ['rentnerpdf_dictionary_thai', 'bin'],
    ['rentnerpdf_dictionary_lao', 'bin'],
    ['rentnerpdf_dictionary_khmer', 'bin'],
    ['rentnerpdf_dictionary_myanmar', 'bin'],
    ['rentnerpdf_invoice', 'wasm'],
    ['NotoSans-Regular', 'ttf'],
    ['NotoSans-Bold', 'ttf'],
    ['NotoSans-Italic', 'ttf'],
    ['NotoSans-BoldItalic', 'ttf'],
] as const

/**
 * The names of the files that `createWorkerEngine()` on the page passes to the
 * worker of the package, as they are in the package and in a build.
 */
const workerFileNames =
    /(?:rentnerpdf_(?:worker|browser|dictionary_\w+)|NotoSans-\w+)(?:-[\w-]+)?\.(?:js|wasm|bin|ttf)/g

/** An import of that worker, which would load the engine on the page. */
const workerImport =
    /\b(?:import|from)\s*\(?\s*["'`][^"'`]*rentnerpdf_worker[\w-]*\.js/

/**
 * Checks the production build: engine code only in the render workers, and
 * every engine file once.
 */
export function checkBuild(dist: string): void {
    const nativeFiles = outputFiles(dist).flatMap(({ path }) => {
        const name = relative(dist, path).replaceAll('\\', '/')
        const native =
            name.endsWith('.node') ||
            nativeImport.test(name) ||
            (/\.[cm]?js$/.test(path) &&
                nativeImport.test(readFileSync(path, 'utf8')))
        return native ? [name] : []
    })
    if (nativeFiles.length > 0)
        throw new Error(
            `The browser output contains native packages or addons:\n${nativeFiles.join('\n')}`,
        )

    const assets = join(dist, 'assets')
    const files = readdirSync(assets)
    const scripts = files.filter((name) => name.endsWith('.js'))
    const workers = scripts.filter((name) => name.startsWith('pdf.worker'))
    const viewers = scripts.filter((name) =>
        /^rentnerpdf_viewer-[\w-]+\.js$/.test(name),
    )
    if (workers.length !== 1)
        throw new Error(
            `Expected one render worker chunk, found ${workers.join(', ') || 'none'}`,
        )
    for (const [name, extension] of engineFiles) {
        const copies = files.filter((file) =>
            new RegExp(`^${name}-[\\w-]+\\.${extension}$`).test(file),
        )
        if (copies.length !== 1)
            throw new Error(
                `Expected one copy of ${name}.${extension} in the build, found ${copies.join(', ') || 'none'}`,
            )
    }
    const glue = scripts.find((name) => name.startsWith('rentnerpdf_wasm-'))!
    const packageWorker = scripts.find((name) =>
        name.startsWith('rentnerpdf_worker-'),
    )!
    const engineScripts = new Set([...workers, ...viewers, glue, packageWorker])
    const pages = scripts
        .filter((name) => !engineScripts.has(name))
        .map((name) => ({
            path: `assets/${name}`,
            text: readFileSync(join(assets, name), 'utf8'),
        }))
    const importers = pages.filter(({ text }) => workerImport.test(text))
    if (importers.length > 0)
        throw new Error(
            `The page bundles import the worker of the package:\n${importers.map(({ path }) => path).join('\n')}`,
        )
    const starters = pages.filter(({ text }) => text.includes(packageWorker))
    if (starters.length !== 1)
        throw new Error(
            `Expected one chunk that starts the worker of the package, found ${starters.map(({ path }) => path).join(', ') || 'none'}`,
        )
    const leaks = clientLeaks(
        pages.map(({ path, text }) => ({
            path,
            // The chunk with the worker's URL names its files as well.
            text: text.replaceAll(
                path === starters[0]?.path ? workerFileNames : wasmAssetUrl,
                '',
            ),
        })),
    )
    if (leaks.length > 0)
        throw new Error(
            `The page bundles hold the engine:\n${leaks.join('\n')}`,
        )
    const worker = readFileSync(join(assets, workers[0] ?? ''), 'utf8')
    if (!worker.includes(glue))
        throw new Error(
            'The render worker does not load the WebAssembly engine',
        )
    function bundled(module: string) {
        return files.find((name) =>
            new RegExp(`^${module}-[\\w-]+\\.wasm$`).test(name),
        )
    }
    const viewerWasm = [
        ...Object.keys(viewerWasmBudgets),
        'rentnerpdf_viewer_layout',
    ].map(bundled)
    if (viewers.length !== 1 || viewerWasm.includes(undefined))
        throw new Error('Expected the bundled viewer worker and its WASM files')
    for (const [module, budget] of Object.entries(viewerWasmBudgets))
        if (statSync(join(assets, bundled(module)!)).size > budget)
            throw new Error(
                `${module}.wasm exceeds its ${budget / 1024} KiB WASM budget`,
            )
    if (
        statSync(join(assets, bundled('rentnerpdf_browser')!)).size >
        browserWasmBudget
    )
        throw new Error(
            `rentnerpdf_browser.wasm exceeds its ${browserWasmBudget / 1024} KiB WASM budget`,
        )
    // The viewer's invoice tab loads the invoice reader on first use, from
    // the copy that the bundler emits for the viewer.
    const invoiceWasm = bundled('rentnerpdf_invoice')!
    if (statSync(join(assets, invoiceWasm)).size > invoiceWasmBudget)
        throw new Error('The invoice module exceeds its 384 KiB WASM budget')
    const viewer = readFileSync(join(assets, viewers[0]!), 'utf8')
    // The worker reads invoice XML for a page that cannot instantiate the
    // reader, with the same copy.
    if (
        !viewerWasm.every((name) => name && viewer.includes(name)) ||
        !viewer.includes(invoiceWasm) ||
        !viewer.includes('rpdf_viewer_open')
    )
        throw new Error('The viewer worker does not use the bundled WASM file')
    if (viewer.includes(bundled('rentnerpdf_wasm_bg')!))
        throw new Error('The viewer worker loads the engine of servers')
    console.log('ok: the render and viewer engines stay in their workers')
}

async function browserSmoke(options: BrowserSmokeOptions): Promise<void> {
    const staged = await stagePackages(options.index)
    const { env } = staged
    let project: string | undefined
    try {
        project = await installFixture(fixture, staged, [
            'dist',
            'dist-app',
            'test-results',
            'playwright-report',
        ])
        mkdirSync(join(project, 'public'), { recursive: true })
        copyFileSync(
            join(root, 'fixtures/fonts', emojiFont),
            join(project, 'public', emojiFont),
        )
        // The directory of the checks with `assetBaseUrl`, copied as the
        // usage guide describes it for other bundlers.
        const installed = join(project, 'node_modules/@rentnerkev/pdf/dist')
        for (const folder of ['wasm/pkg', 'fonts'])
            cpSync(
                join(installed, folder),
                join(project, 'public/rentnerpdf', folder),
                { recursive: true },
            )
        const vite = join(project, 'node_modules/vite/bin/vite.js')
        const playwright = join(project, 'node_modules/@playwright/test/cli.js')
        await run(
            'node',
            [join(project, 'node_modules/typescript/bin/tsc'), '--noEmit'],
            project,
            env,
        )
        await checkClientGuard(project, vite, env)
        await run('node', [vite, 'build'], project, env)
        checkBuild(join(project, 'dist'))
        // The build that `e2e/servers.ts` serves under this base.
        await run(
            'node',
            [vite, 'build', '--base', '/app/', '--outDir', 'dist-app'],
            project,
            env,
        )
        await installBrowsers(playwright, options, project, env)
        const [preview, base, dev] = await Promise.all([
            freePort(),
            freePort(),
            freePort(),
        ])
        await runPlaywright({
            playwright,
            project,
            projects: options.browsers,
            env: {
                ...env,
                PREVIEW_PORT: String(preview),
                BASE_PORT: String(base),
                DEV_PORT: String(dev),
            },
            artifacts: options.artifacts,
        })
    } finally {
        await staged.close()
        if (project !== undefined)
            rmSync(project, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await browserSmoke(parseBrowserOptions(process.argv.slice(2)))
