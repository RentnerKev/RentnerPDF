import { spawn } from 'node:child_process'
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
import {
    freePort,
    run,
    runCaptured,
    stopProcess,
    waitForServer,
} from '../lib/process.ts'
import { isMain, isRecord } from '../lib/runtime.ts'
import { hostTargetName } from '../release/packages.ts'
import {
    installFixture,
    routeScope,
    stagePackages,
    type StagedPackages,
} from './staged-fixture.ts'
import {
    checkTracedPackage,
    megabytes,
    outputFiles,
    packageFiles,
    type TracedPackage,
} from './traced-package.ts'

// Framework consumer check (D-23): installs the staged packages from the
// local registry into a Vite/Nitro app (the committed TanStack Start
// fixture, or an existing project with --project), builds it with each
// Nitro preset, and checks that
// - the client bundle contains no part of the engine, also with a client
//   page that evaluates components from the package root,
// - the server output carries RentnerPDF, its native addon, its fonts and
//   a single React, and runs on its own outside the project,
// - the PDF route answers with a PDF from the native engine,
// - with --dev, the Vite dev server renders the same route,
// - and, in the fixture, the Vite plugin rejects a client page that
//   renders with the engine.

export type Preset = 'node-server' | 'bun'

export interface FrameworkSmokeOptions {
    index: string
    project?: string
    presets: Preset[]
    route: string
    pages: number
    dev: boolean
    /** Relay the metadata of other packages of the scope to npm (--project). */
    relayNpm: boolean
    env: Record<string, string>
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/tanstack-start')

export function parseFrameworkOptions(
    args: readonly string[],
): FrameworkSmokeOptions {
    const values = (flag: string): string[] =>
        args.flatMap((arg, index) =>
            arg === flag ? [args[index + 1] ?? ''] : [],
        )
    const presets = values('--preset')
    if (!presets.every((p): p is Preset => p === 'node-server' || p === 'bun'))
        throw new Error('Unsupported --preset (node-server, bun)')
    const pages = Number(values('--pages')[0] ?? '2')
    if (!Number.isSafeInteger(pages) || pages < 1)
        throw new Error('--pages must be a positive integer')
    const env = Object.fromEntries(
        values('--env').map((pair) => {
            const separator = pair.indexOf('=')
            if (separator < 1) throw new Error(`Invalid --env ${pair}`)
            return [pair.slice(0, separator), pair.slice(separator + 1)]
        }),
    )
    const project = values('--project')[0]
    return {
        index: resolve(values('--index')[0] ?? 'packages/index.json'),
        ...(project === undefined ? {} : { project: resolve(project) }),
        presets: presets.length === 0 ? ['node-server', 'bun'] : presets,
        route: values('--route')[0] ?? '/invoice.pdf',
        pages,
        dev: args.includes('--dev'),
        relayNpm: args.includes('--relay-npm'),
        env,
    }
}

/** Patterns that only the engine, its loaders or its fonts match. */
export const engineMarkers: readonly RegExp[] = [
    /NativeEngine/,
    /renderMarkup/,
    /rentnerpdf_wasm/,
    // The native addons' file names; the JSX runtime's
    // `Symbol.for('rentnerpdf.element')` keys belong in client code.
    /rentnerpdf\.[\w-]+\.node/,
    /NotoSans/,
]

/** Client files that contain part of the engine, with the marker found. */
export function clientLeaks(
    clientFiles: readonly { path: string; text: string }[],
): string[] {
    return clientFiles.flatMap(({ path, text }) => {
        if (path.endsWith('.node')) return [`${path}: native addon`]
        const found = engineMarkers
            .map((marker) => marker.exec(text)?.[0])
            .find((match) => match !== undefined)
        return found === undefined ? [] : [`${path}: ${found}`]
    })
}

export const presetRuntime = (preset: Preset): 'node' | 'bun' =>
    preset === 'bun' ? 'bun' : 'node'

/**
 * A client page that renders on the page without
 * `rentnerPdf({ client: 'allow' })`: its build must fail and name it.
 */
export const engineLeakRoute = `import { createEngine } from '@rentnerkev/pdf'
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
export const engineLeakError =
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

/** Starts a server process, checks the PDF route and stops it. */
async function serve(
    program: string,
    args: readonly string[],
    cwd: string,
    env: NodeJS.ProcessEnv,
    port: number,
    options: FrameworkSmokeOptions,
    label: string,
): Promise<void> {
    const child = spawn(program, [...args], { cwd, env, stdio: 'inherit' })
    try {
        const origin = `http://127.0.0.1:${port}`
        await waitForServer(`${origin}/`, child, 120_000)
        await checkPdf(`${origin}${options.route}`, options.pages, label)
    } finally {
        await stopProcess(child)
    }
}

/**
 * Checks what the build put into `.output` before it runs anywhere; with
 * `only`, the output may hold no native binding but that target's.
 */
function checkOutput(output: string, preset: Preset, only?: string): void {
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
    let traced: TracedPackage
    try {
        traced = checkTracedPackage(
            packageFiles(outputFiles(modules)),
            hostTargetName(),
            only,
        )
    } catch (error) {
        throw new Error(
            `${preset}: ${error instanceof Error ? error.message : String(error)} (is @rentnerkev/pdf kept external?)`,
            { cause: error },
        )
    }
    console.log(
        `ok: ${preset} output with ${traced.targets.join(', ')}; @rentnerkev/pdf ${megabytes(traced.bytes)}`,
    )
}

/**
 * Removes installed RentnerPDF packages from an existing project: staged
 * builds can share a version, and Bun keeps an extracted package of
 * the same version instead of the rebuilt tarball.
 */
export function removeInstalledPackages(project: string): string[] {
    const removed: string[] = []
    const remove = (directory: string, pattern: RegExp) => {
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

/** Nothing to undo. */
const keep = (): void => undefined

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
    const project = await installFixture(fixture, staged, [
        '.output',
        '.nitro',
        '.tanstack',
        join('src', 'routeTree.gen.ts'),
    ])
    return { project, temporary: true, restore: keep }
}

export async function frameworkSmoke(
    options: FrameworkSmokeOptions,
): Promise<void> {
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
            // The fixture's node-server output keeps only the host's native
            // binding (its vite.config.ts reads RENTNERPDF_NATIVE_TARGET);
            // the bun output keeps all of them.
            const only =
                prepared.temporary && preset === 'node-server'
                    ? hostTargetName()
                    : undefined
            rmSync(join(project, '.output'), { recursive: true, force: true })
            // oxlint-disable-next-line no-await-in-loop -- presets build one after another into the same .output
            await run(
                runtime,
                [...(runtime === 'bun' ? ['--bun'] : []), vite, 'build'],
                project,
                {
                    ...env,
                    NITRO_PRESET: preset,
                    ...(only === undefined
                        ? {}
                        : { RENTNERPDF_NATIVE_TARGET: only }),
                },
            )
            // The fixture's routeTree.gen.ts comes from the first build.
            if (index === 0 && prepared.temporary)
                // oxlint-disable-next-line no-await-in-loop -- runs once, after the first build
                await run(
                    'bun',
                    [
                        join(project, 'node_modules/typescript/bin/tsc'),
                        '--noEmit',
                    ],
                    project,
                    env,
                )
            checkOutput(join(project, '.output'), preset, only)
            // Run the output away from the project, as a deployment would.
            const deployed = mkdtempSync(join(tmpdir(), 'rentnerpdf-output-'))
            temporary.push(deployed)
            cpSync(join(project, '.output'), join(deployed, '.output'), {
                recursive: true,
            })
            // oxlint-disable-next-line no-await-in-loop -- one server at a time
            const port = await freePort()
            // oxlint-disable-next-line no-await-in-loop -- one server at a time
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
            )
        }
        if (options.dev) {
            const port = await freePort()
            await serve(
                'bun',
                [
                    '--bun',
                    vite,
                    'dev',
                    '--host',
                    '127.0.0.1',
                    '--port',
                    String(port),
                    '--strictPort',
                ],
                project,
                env,
                port,
                options,
                'vite dev on bun',
            )
        }
        // Only in the fixture's copy: an existing project stays unchanged.
        if (prepared.temporary) await checkClientGuard(project, vite, env)
    } finally {
        restore()
        await staged.close()
        for (const path of temporary)
            rmSync(path, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await frameworkSmoke(parseFrameworkOptions(process.argv.slice(2)))
