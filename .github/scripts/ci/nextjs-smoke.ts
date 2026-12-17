import {
    cpSync,
    existsSync,
    lstatSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    readlinkSync,
    rmSync,
    statSync,
    symlinkSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, isAbsolute, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { flagValue } from '../lib/args.ts'
import {
    installBrowsers,
    parseBrowserSelection,
    runPlaywright,
} from '../lib/playwright.ts'
import { freePort, run, withServer } from '../lib/process.ts'
import { isMain } from '../lib/runtime.ts'
import type { BrowserSelection } from '../lib/Types/playwright.types.ts'
import { hostTargetName } from '../release/packages.ts'
import { checkPdf, clientLeaks } from './framework-smoke.ts'
import {
    installFixture,
    stagePackages,
    type StagedPackages,
} from './staged-fixture.ts'
import { checkTracedPackage, megabytes, outputFiles } from './traced-package.ts'

// Next.js consumer check (#83): installs the staged packages from the
// local registry into the Next.js fixture, builds it with
// `output: 'standalone'` and checks that
// - the client output contains no part of the engine,
// - the standalone server carries RentnerPDF's fonts, its WebAssembly
//   engine and the host's single native package, and runs on its own
//   outside the project,
// - the App Router route (own JSX runtime) and the Pages Router API route
//   (React with hooks) answer with PDFs from both engines.
// Then it builds the example for React developers (examples/nextjs, #321)
// with the same packages and runs the fixture's Playwright tests against
// `next start`: the viewer and the live preview in client components, with
// pages from the server and from the WebAssembly engine in a Web Worker.

interface NextjsSmokeOptions extends BrowserSelection {
    index: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/nextjs')
const example = join(root, 'examples/nextjs')
/** What `next build` and `next dev` write into a project. */
const generated = ['.next', 'next-env.d.ts']

export function parseNextjsOptions(
    args: readonly string[],
): NextjsSmokeOptions {
    return {
        index: resolve(flagValue(args, '--index') ?? 'packages/index.json'),
        ...parseBrowserSelection(args),
    }
}

/** The routes of the fixture and the pages each renders. */
export const routes = [
    { path: '/invoice.pdf', pages: 2, label: 'App Router, own JSX runtime' },
    { path: '/api/report', pages: 2, label: 'Pages Router, React hooks' },
] as const

/** Fails when the client output contains part of the engine. */
function checkClient(project: string): void {
    const output = join(project, '.next/static')
    const leaks = clientLeaks(
        outputFiles(output).map(({ path }) => ({
            path: relative(project, path),
            text: /\.(?:m?js|css|html)$/.test(path)
                ? readFileSync(path, 'utf8')
                : '',
        })),
    )
    if (leaks.length > 0)
        throw new Error(
            `The client output contains the engine:\n${leaks.join('\n')}`,
        )
}

/**
 * Where a link of the standalone output points in its copy. The output
 * mirrors the project, so links into the output or into the project (Bun's
 * absolute junctions on Windows) map to the same place in the copy.
 */
export function copiedLinkTarget(
    target: string,
    roots: { standalone: string; project: string; copy: string },
): string {
    for (const base of [roots.standalone, roots.project]) {
        const inside = relative(base, target)
        if (!inside.startsWith('..') && !isAbsolute(inside))
            return join(roots.copy, inside)
    }
    throw new Error(`The standalone output links outside itself: ${target}`)
}

/**
 * Copies the standalone output with its package links. Directory links
 * become junctions on Windows, which need no developer mode.
 */
function copyStandalone(
    standalone: string,
    project: string,
    copy: string,
): void {
    const roots = { standalone, project, copy }
    const links: [string, string][] = []
    cpSync(standalone, copy, {
        recursive: true,
        filter: (source) => {
            if (!lstatSync(source).isSymbolicLink()) return true
            const target = resolve(dirname(source), readlinkSync(source))
            links.push([
                copiedLinkTarget(target, roots),
                join(copy, relative(standalone, source)),
            ])
            return false
        },
    })
    for (const [target, link] of links) {
        mkdirSync(dirname(link), { recursive: true })
        symlinkSync(
            target,
            link,
            statSync(target, { throwIfNoEntry: false })?.isDirectory() === false
                ? 'file'
                : 'junction',
        )
    }
}

/** Runs the standalone server away from the project and checks every route. */
async function serveStandalone(
    standalone: string,
    env: NodeJS.ProcessEnv,
    label: string,
): Promise<void> {
    const port = await freePort()
    await withServer(
        'node',
        ['server.js'],
        standalone,
        {
            ...env,
            NODE_ENV: 'production',
            HOSTNAME: '127.0.0.1',
            PORT: String(port),
        },
        port,
        async (origin) => {
            for (const route of routes)
                for (const backend of ['native', 'wasm'] as const)
                    // oxlint-disable-next-line no-await-in-loop -- one request at a time keeps the timings apart
                    await checkPdf(
                        `${origin}${route.path}${backend === 'wasm' ? '?backend=wasm' : ''}`,
                        route.pages,
                        `${label}: ${route.label} on ${backend}`,
                        backend,
                    )
        },
    )
}

/** Builds an installed project; returns the path of its Next.js CLI. */
async function buildProject(
    project: string,
    env: NodeJS.ProcessEnv,
): Promise<string> {
    const next = join(project, 'node_modules/next/dist/bin/next')
    if (!existsSync(next)) throw new Error(`No Next.js in ${project}`)
    await run('node', [next, 'build'], project, env)
    return next
}

/**
 * Builds the example, which also type-checks it, and runs the Playwright
 * tests of the installed fixture in `tests` against its server.
 */
async function checkExample(
    tests: string,
    staged: StagedPackages,
    env: NodeJS.ProcessEnv,
    options: NextjsSmokeOptions,
): Promise<void> {
    const project = await installFixture(example, staged, generated)
    try {
        const next = await buildProject(project, env)
        const playwright = join(tests, 'node_modules/@playwright/test/cli.js')
        await installBrowsers(playwright, options, tests, env)
        const port = await freePort()
        await withServer(
            'node',
            [next, 'start', '--hostname', '127.0.0.1', '--port', String(port)],
            project,
            env,
            port,
            (origin) =>
                runPlaywright({
                    playwright,
                    project: tests,
                    projects: options.browsers,
                    env: { ...env, EXAMPLE_URL: origin },
                    artifacts: options.artifacts,
                }),
        )
    } finally {
        rmSync(project, { recursive: true, force: true })
    }
}

async function nextjsSmoke(options: NextjsSmokeOptions): Promise<void> {
    const staged = await stagePackages(options.index)
    const temporary: string[] = []
    try {
        const project = await installFixture(fixture, staged, generated)
        temporary.push(project)
        const host = hostTargetName()
        const env: NodeJS.ProcessEnv = {
            ...staged.env,
            NEXT_TELEMETRY_DISABLED: '1',
        }
        await buildProject(project, env)
        // next-env.d.ts comes from the build.
        await run(
            'bun',
            [join(project, 'node_modules/typescript/bin/tsc'), '--noEmit'],
            project,
            env,
        )
        checkClient(project)
        const standalone = join(project, '.next/standalone')
        const deployed = mkdtempSync(join(tmpdir(), 'rentnerpdf-next-'))
        temporary.push(deployed)
        copyStandalone(standalone, project, deployed)
        const bytes = checkTracedPackage(outputFiles(deployed), host)
        console.log(
            `ok: standalone output with @rentnerkev/pdf-${host}; RentnerPDF packages ${megabytes(bytes)}`,
        )
        await serveStandalone(deployed, env, 'standalone output')
        await checkExample(project, staged, env, options)
    } finally {
        await staged.close()
        for (const directory of temporary)
            rmSync(directory, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url)) {
    await nextjsSmoke(parseNextjsOptions(process.argv.slice(2)))
}
