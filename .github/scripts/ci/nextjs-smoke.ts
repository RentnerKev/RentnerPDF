import { spawn } from 'node:child_process'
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
import { freePort, run, stopProcess, waitForServer } from '../lib/process.ts'
import { isMain } from '../lib/runtime.ts'
import { hostTargetName } from '../release/packages.ts'
import { checkPdf, clientLeaks } from './framework-smoke.ts'
import { installFixture, stagePackages } from './staged-fixture.ts'
import {
    checkTracedPackage,
    megabytes,
    outputFiles,
    packageFiles,
    type TracedPackage,
} from './traced-package.ts'

// Next.js consumer check (#83): installs the staged packages from the
// local registry into the Next.js fixture, builds it with
// `output: 'standalone'` and checks that
// - the client output contains no part of the engine,
// - the standalone server carries RentnerPDF's fonts, its WebAssembly
//   engine and native bindings, and runs on its own outside the project,
// - the App Router route (own JSX runtime) and the Pages Router API route
//   (React with hooks) answer with PDFs from both engines,
// - with RENTNERPDF_NATIVE_TARGET, the output keeps only that native
//   binding next to the WebAssembly engine, is smaller, and still renders.

export interface NextjsSmokeOptions {
    index: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/nextjs')

export function parseNextjsOptions(
    args: readonly string[],
): NextjsSmokeOptions {
    const index = args[args.indexOf('--index') + 1]
    return {
        index: resolve(
            args.includes('--index') && index !== undefined
                ? index
                : 'packages/index.json',
        ),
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
    const child = spawn('node', ['server.js'], {
        cwd: standalone,
        env: {
            ...env,
            NODE_ENV: 'production',
            HOSTNAME: '127.0.0.1',
            PORT: String(port),
        },
        stdio: 'inherit',
    })
    try {
        const origin = `http://127.0.0.1:${port}`
        await waitForServer(`${origin}/`, child, 120_000)
        for (const route of routes)
            for (const backend of ['native', 'wasm'] as const)
                // oxlint-disable-next-line no-await-in-loop -- one request at a time keeps the timings apart
                await checkPdf(
                    `${origin}${route.path}${backend === 'wasm' ? '?backend=wasm' : ''}`,
                    route.pages,
                    `${label}: ${route.label} on ${backend}`,
                    backend,
                )
    } finally {
        await stopProcess(child)
    }
}

export async function nextjsSmoke(options: NextjsSmokeOptions): Promise<void> {
    const staged = await stagePackages(options.index)
    const temporary: string[] = []
    try {
        const project = await installFixture(fixture, staged, [
            '.next',
            'next-env.d.ts',
        ])
        temporary.push(project)
        const next = join(project, 'node_modules/next/dist/bin/next')
        if (!existsSync(next)) throw new Error(`No Next.js in ${project}`)
        const host = hostTargetName()
        const builds = [
            { label: 'all native bindings', target: undefined },
            { label: `pruned to ${host}`, target: host },
        ]
        const traced: TracedPackage[] = []
        for (const [index, build] of builds.entries()) {
            rmSync(join(project, '.next'), { recursive: true, force: true })
            const env: NodeJS.ProcessEnv = {
                ...staged.env,
                NEXT_TELEMETRY_DISABLED: '1',
                ...(build.target === undefined
                    ? {}
                    : { RENTNERPDF_NATIVE_TARGET: build.target }),
            }
            // oxlint-disable-next-line no-await-in-loop -- builds one after another into the same .next
            await run('node', [next, 'build'], project, env)
            // next-env.d.ts comes from the first build.
            if (index === 0)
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
            checkClient(project)
            const standalone = join(project, '.next/standalone')
            const output = checkTracedPackage(
                packageFiles(outputFiles(standalone)),
                host,
                build.target,
            )
            traced.push(output)
            console.log(
                `ok: standalone output with ${build.label}: ${output.targets.join(', ')}; @rentnerkev/pdf ${megabytes(output.bytes)}`,
            )
            // Run the output away from the project, as a deployment would.
            const deployed = mkdtempSync(join(tmpdir(), 'rentnerpdf-next-'))
            temporary.push(deployed)
            copyStandalone(standalone, project, deployed)
            // oxlint-disable-next-line no-await-in-loop -- one server at a time
            await serveStandalone(deployed, env, build.label)
        }
        const [full, pruned] = traced
        if (
            full === undefined ||
            pruned === undefined ||
            pruned.bytes >= full.bytes
        )
            throw new Error(
                'Pruning the native bindings did not shrink the output',
            )
        console.log(
            `ok: pruning saves ${megabytes(full.bytes - pruned.bytes)} of @rentnerkev/pdf in the standalone output`,
        )
    } finally {
        await staged.close()
        for (const directory of temporary)
            rmSync(directory, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url)) {
    await nextjsSmoke(parseNextjsOptions(process.argv.slice(2)))
}
