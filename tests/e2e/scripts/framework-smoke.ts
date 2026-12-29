import {
    cpSync,
    existsSync,
    mkdtempSync,
    readFileSync,
    readdirSync,
    realpathSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { flagValues } from '../../../scripts/lib/args.ts'
import {
    installBrowsers,
    parseBrowserSelection,
    playwrightBin,
    runPlaywright,
} from './lib/playwright.ts'
import {
    freePort,
    run,
    runCaptured,
    withServer,
} from '../../../scripts/lib/process.ts'
import { isMain, isRecord } from '../../../scripts/lib/runtime.ts'
import type { BrowserSelection } from './lib/Types/playwright.types.ts'
import { hostTargetName } from '../../../scripts/package-targets.ts'
import { checkPreviewRoute } from './preview-route.ts'
import { checkExample, type RunnableExample } from './runnable-example.ts'
import {
    installFixture,
    routeScope,
    stagePackages,
    type StagedPackages,
} from './staged-fixture.ts'
import { checkTracedPackage, megabytes, outputFiles } from './traced-package.ts'

// Framework consumer check (D-23): installs the staged packages from the
// local registry into a Vite/Nitro app (the committed TanStack Start
// fixture, or an existing project with --project), builds it with each
// Nitro preset, and checks that
// - the client bundle contains no part of the engine, also with a client
//   page that evaluates components from the package root,
// - the server output carries RentnerPDF, its host's native package, its
//   fonts and the WebAssembly engine, as well as a single React,
// - the relocated fixture renders a PDF with each engine, and its preview
//   route answers pages, refused bodies and browsers that leave,
// - with --dev, the Vite dev server renders the same route, and with
//   --example as well, an open page follows the changes of a PDF document,
// - in the fixture, the Vite plugin rejects a client page that renders
//   with the engine,
// - and, with --example, the TanStack Start example
//   (examples/tanstack-start) builds with the same packages and passes the
//   fixture's Playwright tests against its node-server output: the viewer
//   and the live preview with pages from a server route and from the
//   WebAssembly engine in a Web Worker.

type Preset = 'node-server' | 'bun'

interface FrameworkSmokeOptions extends BrowserSelection {
    index: string
    project?: string
    presets: Preset[]
    route: string
    pages: number
    dev: boolean
    /** Relay the metadata of other packages of the scope to npm (--project). */
    relayNpm: boolean
    /** Run the example's browser tests (only with the fixture). */
    example: boolean
    env: Record<string, string>
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, 'tests/e2e/fixtures/tanstack-start')
/** What `vite build` and `vite dev` write into a TanStack Start project. */
const generated = [
    '.output',
    '.nitro',
    '.tanstack',
    join('src', 'routeTree.gen.ts'),
]

export function parseFrameworkOptions(
    args: readonly string[],
): FrameworkSmokeOptions {
    const presets = flagValues(args, '--preset')
    if (!presets.every((p): p is Preset => p === 'node-server' || p === 'bun'))
        throw new Error('Unsupported --preset (node-server, bun)')
    const pages = Number(flagValues(args, '--pages')[0] ?? '2')
    if (!Number.isSafeInteger(pages) || pages < 1)
        throw new Error('--pages must be a positive integer')
    const env = Object.fromEntries(
        flagValues(args, '--env').map((pair) => {
            const separator = pair.indexOf('=')
            if (separator < 1) throw new Error(`Invalid --env ${pair}`)
            return [pair.slice(0, separator), pair.slice(separator + 1)]
        }),
    )
    const project = flagValues(args, '--project')[0]
    const example = args.includes('--example')
    if (example && project !== undefined)
        throw new Error('--example runs with the fixture, not with --project')
    return {
        index: resolve(flagValues(args, '--index')[0] ?? 'packages/index.json'),
        ...(project === undefined ? {} : { project: resolve(project) }),
        presets: presets.length === 0 ? ['node-server', 'bun'] : presets,
        route: flagValues(args, '--route')[0] ?? '/invoice.pdf',
        pages,
        dev: args.includes('--dev'),
        relayNpm: args.includes('--relay-npm'),
        example,
        env,
        ...parseBrowserSelection(args),
    }
}

/** Patterns that only the engine, its loaders or its fonts match. */
export const nativeImport =
    /@rentnerkev[/+]pdf-(?:linux|win32)-[\w-]+|rentnerpdf\.[\w-]+\.node/

const engineMarkers: readonly RegExp[] = [
    /NativeEngine/,
    /renderMarkup/,
    /rentnerpdf_w(?:asm|orker)/,
    // The native addons' file names; the JSX runtime's
    // `Symbol.for('rentnerpdf.element')` keys belong in client code.
    nativeImport,
    /NotoSans/,
    // The event of `vite dev` that open pages listen to.
    /rentnerpdf:document-change/,
]

/** Client files with part of the engine or of `vite dev`, by the marker found. */
export function clientLeaks(
    clientFiles: readonly { path: string; text: string }[],
): string[] {
    return clientFiles.flatMap(({ path, text }) => {
        if (path.endsWith('.node')) return [`${path}: native addon`]
        const found = engineMarkers
            .map((marker) => marker.exec(text)?.[0] ?? marker.exec(path)?.[0])
            .find((match) => match !== undefined)
        return found === undefined ? [] : [`${path}: ${found}`]
    })
}

export function presetRuntime(preset: Preset): 'node' | 'bun' {
    return preset === 'bun' ? 'bun' : 'node'
}

/**
 * A client page that renders on the page without
 * `rentnerPdf({ client: 'allow' })`: its build must fail and name it.
 */
const engineLeakRoute = `import { createEngine } from '@rentnerkev/pdf'
import { createFileRoute } from '@tanstack/react-router'

// Written by the consumer check: the client build must reject this page.
async function renderOnThePage() {
    const engine = await createEngine({ backend: 'wasm' })
    await engine.close()
}

function EngineLeak() {
    return (
        <button type="button" onClick={renderOnThePage}>
            PDF
        </button>
    )
}

export const Route = createFileRoute('/engine-leak')({ component: EngineLeak })
`

/** The build error the Vite plugin reports for the engine leak page. */
const engineLeakError =
    'src/routes/engine-leak.tsx imports the RentnerPDF engine'

/**
 * Builds the project with a client page that renders on the page: the
 * Vite plugin's bundle check must fail the build and name the page. The
 * page is removed again afterwards.
 */
async function checkClientGuard(
    project: string,
    vite: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    const page = join(project, 'src/routes/engine-leak.tsx')
    writeFileSync(page, engineLeakRoute)
    try {
        const { code, output } = await runCaptured(
            'node',
            [vite, 'build'],
            project,
            { ...env, NITRO_PRESET: 'node-server' },
        )
        if (code === 0)
            throw new Error(
                'The client build with engine code on a page succeeded; the Vite plugin must reject it',
            )
        if (!output.includes(engineLeakError))
            throw new Error(
                `The client build failed without naming the page (expected "${engineLeakError}")`,
            )
        console.log('ok: the client build rejects engine code on a page')
    } finally {
        rmSync(page, { force: true })
    }
}

/** Requests a PDF route and checks the answer and the engine behind it. */
export async function checkPdf(
    url: string,
    pages: number,
    label: string,
    backend: 'native' | 'wasm' = 'native',
): Promise<void> {
    const response = await fetch(url, { signal: AbortSignal.timeout(120_000) })
    const bytes = new Uint8Array(await response.arrayBuffer())
    const problems = [
        response.status === 200 ? '' : `status ${response.status}`,
        response.headers.get('content-type')?.startsWith('application/pdf')
            ? ''
            : `content-type ${response.headers.get('content-type')}`,
        new TextDecoder().decode(bytes.subarray(0, 5)) === '%PDF-'
            ? ''
            : 'no %PDF- header',
        response.headers.get('x-pdf-backend') === backend
            ? ''
            : `backend ${response.headers.get('x-pdf-backend')}`,
        response.headers.get('x-pdf-pages') === String(pages)
            ? ''
            : `pages ${response.headers.get('x-pdf-pages')}, expected ${pages}`,
        response.headers.get('x-pdf-warnings') === '0'
            ? ''
            : `${response.headers.get('x-pdf-warnings')} warnings`,
    ].filter(Boolean)
    if (problems.length > 0)
        throw new Error(
            `${label}: ${problems.join(', ')}\n${new TextDecoder().decode(bytes.subarray(0, 600))}`,
        )
    console.log(`ok: ${label} (${bytes.length} bytes, ${pages} pages)`)
}

/** Requests a route that answers with `pdfResponse(request, …)`. */
export async function checkPdfResponse(
    url: string,
    filename: string,
    label: string,
): Promise<void> {
    const response = await fetch(url, { signal: AbortSignal.timeout(120_000) })
    const bytes = new Uint8Array(await response.arrayBuffer())
    const answer = {
        status: response.status,
        type: response.headers.get('content-type'),
        disposition: response.headers.get('content-disposition'),
        start: new TextDecoder().decode(bytes.subarray(0, 5)),
    }
    const expected = {
        status: 200,
        type: 'application/pdf',
        disposition: `inline; filename="${filename}"`,
        start: '%PDF-',
    }
    if (JSON.stringify(answer) !== JSON.stringify(expected))
        throw new Error(`${label}: ${JSON.stringify(answer)}`)
    console.log(`ok: ${label} (${bytes.length} bytes)`)
}

/** Starts a server process, checks the PDF route and stops it. */
async function serve(
    program: string,
    args: readonly string[],
    cwd: string,
    env: NodeJS.ProcessEnv,
    port: number,
    options: FrameworkSmokeOptions,
    label: string,
    isFixture = false,
): Promise<void> {
    await withServer(program, args, cwd, env, port, async (origin, output) => {
        await checkPdf(`${origin}${options.route}`, options.pages, label)
        if (!isFixture) return
        await checkPdf(
            `${origin}${options.route}?backend=wasm`,
            options.pages,
            `${label} with WebAssembly`,
            'wasm',
        )
        await checkPdfResponse(
            `${origin}/api/invoices/RE-2026-0042`,
            'RE-2026-0042.pdf',
            `${label}: pdfResponse()`,
        )
        await checkPreviewRoute(
            `${origin}/api/preview`,
            `${label}: previewResponse()`,
            output,
        )
    })
}

/** The route of the fixture's page with a viewer and a live preview. */
const documentsRoute = `import { createFileRoute } from '@tanstack/react-router'
import { Documents } from '../components/documents.tsx'

// Written by the consumer check for \`vite dev\`.
export const Route = createFileRoute('/documents')({ component: Documents })
`

/**
 * Runs the browser tests that change the fixture's modules while its page is
 * open in `vite dev`. They share the files, so one test runs at a time.
 */
async function checkDocumentChanges(
    dev: readonly string[],
    project: string,
    env: NodeJS.ProcessEnv,
    port: number,
    { artifacts, browsers }: BrowserSelection,
): Promise<void> {
    const route = join(project, 'src/routes/documents.tsx')
    writeFileSync(route, documentsRoute)
    try {
        await withServer('bun', dev, project, env, port, (origin) =>
            runPlaywright({
                playwright: playwrightBin(project),
                project,
                projects: browsers,
                file: 'document-changes.spec.ts',
                workers: 1,
                env: { ...env, EXAMPLE_URL: origin },
                artifacts,
            }),
        )
    } finally {
        rmSync(route, { force: true })
    }
}

/** Checks the contents of the relocated build. */
function checkOutput(output: string, preset: Preset): void {
    const leaks = clientLeaks(
        outputFiles(join(output, 'public')).map(({ path }) => ({
            path: relative(output, path),
            text: /\.(?:m?js|css|html)$/.test(path)
                ? readFileSync(path, 'utf8')
                : '',
        })),
    )
    if (leaks.length > 0)
        throw new Error(
            `The client bundle contains the engine:\n${leaks.join('\n')}`,
        )
    const modules = join(output, 'server/node_modules')
    const missing = ['react/package.json', 'react-dom/package.json'].filter(
        (path) => !existsSync(join(modules, path)),
    )
    if (missing.length > 0)
        throw new Error(
            `${preset}: the server output lacks ${missing.join(', ')} (is React kept external?)`,
        )
    const host = hostTargetName()
    let bytes: number
    try {
        bytes = checkTracedPackage(outputFiles(join(output, 'server')), host)
    } catch (error) {
        throw new Error(
            `${preset}: ${error instanceof Error ? error.message : String(error)} (is @rentnerkev/pdf kept external?)`,
            { cause: error },
        )
    }
    console.log(
        `ok: ${preset} output with @rentnerkev/pdf-${host}; RentnerPDF packages ${megabytes(bytes)}`,
    )
}

/**
 * Removes installed RentnerPDF packages from an existing project: staged
 * builds can share a version, and Bun keeps an extracted package of
 * the same version instead of the rebuilt tarball.
 */
export function removeInstalledPackages(project: string): string[] {
    const removed: string[] = []
    function remove(directory: string, pattern: RegExp) {
        let names: string[]
        try {
            names = readdirSync(directory)
        } catch (error) {
            if (isRecord(error) && error.code === 'ENOENT') return
            throw error
        }
        for (const name of names)
            if (pattern.test(name)) {
                rmSync(join(directory, name), { recursive: true, force: true })
                removed.push(join(directory, name))
            }
    }
    remove(join(project, 'node_modules/@rentnerkev'), /^pdf(?:-|$)/)
    remove(join(project, 'node_modules/.bun'), /^@rentnerkev\+pdf(?:-|@)/)
    return removed
}

function viteBin(project: string): string {
    const bin = join(project, 'node_modules/vite/bin/vite.js')
    if (!existsSync(bin)) throw new Error(`No Vite in ${project}`)
    return bin
}

/** Type-checks a project after its build wrote `routeTree.gen.ts`. */
async function typecheck(
    project: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    await run(
        'bun',
        [join(project, 'node_modules/typescript/bin/tsc'), '--noEmit'],
        project,
        env,
    )
}

/** The example, built with the node-server preset and run with Node.js. */
const example: RunnableExample = {
    directory: join(root, 'examples/tanstack-start'),
    generated,
    async build(project, env) {
        await run('node', [viteBin(project), 'build'], project, {
            ...env,
            NITRO_PRESET: 'node-server',
        })
        await typecheck(project, env)
    },
    server: (_project, port) => ({
        program: 'node',
        args: ['.output/server/index.mjs'],
        env: { NODE_ENV: 'production', HOST: '127.0.0.1', PORT: String(port) },
    }),
}

/** Nothing to undo. */
function keep(): void {
    return undefined
}

async function prepareProject(
    options: FrameworkSmokeOptions,
    staged: StagedPackages,
): Promise<{ project: string; temporary: boolean; restore: () => void }> {
    const { env, registry, version } = staged
    if (options.project !== undefined) {
        // The long path: Vite's dev server does not match Windows 8.3 names.
        const project = realpathSync.native(options.project)
        const restore = routeScope(project, registry)
        // A previous run's lockfile entry points at that run's registry.
        const manifest = readFileSync(join(project, 'package.json'), 'utf8')
        if (manifest.includes('"@rentnerkev/pdf"'))
            await run('bun', ['remove', '@rentnerkev/pdf'], project, env)
        removeInstalledPackages(project)
        await run('bun', ['add', `@rentnerkev/pdf@${version}`], project, env)
        return { project, temporary: false, restore }
    }
    const project = await installFixture(fixture, staged, generated)
    return { project, temporary: true, restore: keep }
}

async function frameworkSmoke(options: FrameworkSmokeOptions): Promise<void> {
    const staged = await stagePackages(options.index, {
        relayNpm: options.relayNpm,
        env: options.env,
    })
    const { env } = staged
    const temporary: string[] = []
    let restore = keep
    try {
        const prepared = await prepareProject(options, staged)
        if (prepared.temporary) temporary.push(prepared.project)
        restore = prepared.restore
        const { project } = prepared
        const vite = viteBin(project)
        for (const [index, preset] of options.presets.entries()) {
            const runtime = presetRuntime(preset)
            rmSync(join(project, '.output'), { recursive: true, force: true })
            // eslint-disable-next-line no-await-in-loop -- presets build one after another into the same .output
            await run(
                runtime,
                [...(runtime === 'bun' ? ['--bun'] : []), vite, 'build'],
                project,
                {
                    ...env,
                    NITRO_PRESET: preset,
                },
            )
            // The fixture's routeTree.gen.ts comes from the first build.
            if (index === 0 && prepared.temporary)
                // eslint-disable-next-line no-await-in-loop -- runs once, after the first build
                await typecheck(project, env)
            // Run the output away from the project, as a deployment would.
            const deployed = mkdtempSync(join(tmpdir(), 'rentnerpdf-output-'))
            temporary.push(deployed)
            cpSync(join(project, '.output'), join(deployed, '.output'), {
                recursive: true,
                verbatimSymlinks: true,
            })
            checkOutput(join(deployed, '.output'), preset)
            // eslint-disable-next-line no-await-in-loop -- one server at a time
            const port = await freePort()
            // eslint-disable-next-line no-await-in-loop -- one server at a time
            await serve(
                runtime,
                ['.output/server/index.mjs'],
                deployed,
                {
                    ...env,
                    NODE_ENV: 'production',
                    HOST: '127.0.0.1',
                    PORT: String(port),
                },
                port,
                options,
                `${preset} output on ${runtime}`,
                prepared.temporary,
            )
        }
        if (options.example)
            await installBrowsers(playwrightBin(project), options, project, env)
        if (options.dev) {
            const port = await freePort()
            const dev = [
                '--bun',
                vite,
                'dev',
                '--host',
                '127.0.0.1',
                '--port',
                String(port),
                '--strictPort',
            ]
            const label = 'vite dev on bun'
            await serve('bun', dev, project, env, port, options, label)
            if (options.example)
                await checkDocumentChanges(dev, project, env, port, options)
        }
        // Only in the fixture's copy: an existing project stays unchanged.
        if (prepared.temporary) await checkClientGuard(project, vite, env)
        if (options.example)
            await checkExample(example, project, staged, env, options)
    } finally {
        restore()
        await staged.close()
        for (const path of temporary)
            rmSync(path, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await frameworkSmoke(parseFrameworkOptions(process.argv.slice(2)))
