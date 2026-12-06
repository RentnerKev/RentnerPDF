import {
    cpSync,
    existsSync,
    mkdirSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { freePort, run, runCaptured } from '../lib/process.ts'
import { isMain } from '../lib/runtime.ts'
import { clientLeaks, nativeImport } from './framework-smoke.ts'
import { installFixture, stagePackages } from './staged-fixture.ts'
import { outputFiles } from './traced-package.ts'

// Browser consumer check (#80): installs the staged package from the local
// registry into the Vite preview fixture (.github/fixtures/vite-preview)
// and checks that
// - the Vite plugin rejects client pages that keep server-only code
//   (`renderToPdf()` from the React entry, `createEngine()` from the root,
//   `@rentnerkev/pdf/node`),
// - the production build with `usePdf()`, `<PdfPreview>` and
//   `createWorkerEngine()` passes, its pages hold no engine code and its
//   render worker does,
// - and the Playwright tests of the fixture pass in Chromium and Firefox
//   against `vite preview`: the worker engine and the React preview.

export type BrowserName = 'chromium' | 'firefox'

export interface BrowserSmokeOptions {
    index: string
    browsers: BrowserName[]
    /** Download the browsers of the fixture's Playwright version first. */
    installBrowsers: boolean
    /** With the browsers, install their system packages (Linux CI). */
    withDependencies: boolean
    /** Where to copy Playwright's test results (traces of failed tests). */
    artifacts?: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/vite-preview')

export function parseBrowserOptions(
    args: readonly string[],
): BrowserSmokeOptions {
    const values = (flag: string): string[] =>
        args.flatMap((arg, index) =>
            arg === flag ? [args[index + 1] ?? ''] : [],
        )
    const browsers = values('--browser')
    if (
        !browsers.every(
            (name): name is BrowserName =>
                name === 'chromium' || name === 'firefox',
        )
    )
        throw new Error('Unsupported --browser (chromium, firefox)')
    const artifacts = values('--artifacts')[0]
    return {
        index: resolve(values('--index')[0] ?? 'packages/index.json'),
        browsers: browsers.length === 0 ? ['chromium', 'firefox'] : browsers,
        installBrowsers: args.includes('--install-browsers'),
        withDependencies: args.includes('--with-deps'),
        ...(artifacts === undefined ? {} : { artifacts: resolve(artifacts) }),
    }
}

/** A client page the Vite plugin must reject, and the error that names it. */
export interface GuardCase {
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
            // oxlint-disable-next-line no-await-in-loop -- one build at a time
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

/** Checks the production build: engine code only in the render worker. */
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
    const scripts = readdirSync(assets).filter((name) => name.endsWith('.js'))
    const workers = scripts.filter((name) => name.startsWith('pdf.worker'))
    if (workers.length !== 1)
        throw new Error(
            `Expected one render worker chunk, found ${workers.join(', ') || 'none'}`,
        )
    const leaks = clientLeaks(
        scripts
            .filter((name) => !workers.includes(name))
            .map((name) => ({
                path: `assets/${name}`,
                text: readFileSync(join(assets, name), 'utf8').replaceAll(
                    wasmAssetUrl,
                    '',
                ),
            })),
    )
    if (leaks.length > 0)
        throw new Error(
            `The page bundles hold the engine:\n${leaks.join('\n')}`,
        )
    const worker = readFileSync(join(assets, workers[0] ?? ''), 'utf8')
    if (!worker.includes('rentnerpdf_wasm'))
        throw new Error(
            'The render worker does not load the WebAssembly engine',
        )
    const engineFiles = [
        'rentnerpdf/wasm/pkg/rentnerpdf_wasm.js',
        'rentnerpdf/wasm/pkg/rentnerpdf_wasm_bg.wasm',
        'rentnerpdf/fonts/NotoSans-Regular.ttf',
    ].filter((path) => !existsSync(join(dist, path)))
    if (engineFiles.length > 0)
        throw new Error(`The build lacks ${engineFiles.join(', ')}`)
    console.log('ok: the pages hold no engine code; the render worker does')
}

export async function browserSmoke(
    options: BrowserSmokeOptions,
): Promise<void> {
    const staged = await stagePackages(options.index)
    const { env } = staged
    let project: string | undefined
    try {
        project = await installFixture(fixture, staged, [
            'dist',
            'test-results',
            'playwright-report',
        ])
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
        if (options.installBrowsers)
            await run(
                'node',
                [
                    playwright,
                    'install',
                    ...(options.withDependencies ? ['--with-deps'] : []),
                    ...options.browsers,
                ],
                project,
                env,
            )
        const port = await freePort()
        try {
            await run(
                'node',
                [
                    playwright,
                    'test',
                    ...options.browsers.map((name) => `--project=${name}`),
                ],
                project,
                { ...env, PREVIEW_PORT: String(port) },
            )
        } finally {
            const results = join(project, 'test-results')
            if (options.artifacts !== undefined && existsSync(results))
                cpSync(results, options.artifacts, { recursive: true })
        }
    } finally {
        await staged.close()
        if (project !== undefined)
            rmSync(project, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await browserSmoke(parseBrowserOptions(process.argv.slice(2)))
