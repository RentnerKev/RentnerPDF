import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { Server } from 'bun'
import { freePort, run, stopProcess, waitForServer } from '../lib/process.ts'
import { isMain } from '../lib/runtime.ts'
import type { BrowserName } from './browser-smoke.ts'

// Playground end-to-end check (#81): runs the Playwright tests of
// .github/fixtures/playground in Chromium and Firefox against
// - the static build (`bun run playground:build`) behind a plain file
//   server below a subpath, as a static host would serve it: the editor's
//   source is transpiled in the browser, and problems name its lines,
// - and the development server (`bun run playground:dev`) previewing the
//   fixture app's own document file: it re-renders after changes on disk,
//   and problems name the app's files and lines.

export interface PlaygroundE2eOptions {
    browsers: BrowserName[]
    /** Download the browsers of the fixture's Playwright version first. */
    installBrowsers: boolean
    /** With the browsers, install their system packages (Linux CI). */
    withDependencies: boolean
    /** Where to copy Playwright's test results (traces of failed tests). */
    artifacts?: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/playground')

/** The subpath of the static build, as on a project page. */
export const basePath = '/RentnerPDF/'

export function parsePlaygroundOptions(
    args: readonly string[],
): PlaygroundE2eOptions {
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
        browsers: browsers.length === 0 ? ['chromium', 'firefox'] : browsers,
        installBrowsers: args.includes('--install-browsers'),
        withDependencies: args.includes('--with-deps'),
        ...(artifacts === undefined ? {} : { artifacts: resolve(artifacts) }),
    }
}

const notFound = (): Response => new Response('Not found', { status: 404 })

/**
 * A plain file server for `dir`: its files with the types of their
 * extensions, `index.html` for a folder and nothing else, as a static host
 * serves them. It knows nothing of the playground.
 */
export function serveStatic(dir: string, port: number): Server<undefined> {
    const site = resolve(dir)
    return Bun.serve({
        hostname: '127.0.0.1',
        port,
        async fetch(request) {
            const { pathname } = new URL(request.url)
            let path: string
            try {
                path = resolve(site, `.${decodeURIComponent(pathname)}`)
            } catch {
                return notFound()
            }
            if (path !== site && !path.startsWith(site + sep)) return notFound()
            if (statSync(path, { throwIfNoEntry: false })?.isDirectory()) {
                if (!pathname.endsWith('/'))
                    return new Response(null, {
                        status: 301,
                        headers: { location: `${pathname}/` },
                    })
                path = join(path, 'index.html')
            }
            const file = Bun.file(path)
            return (await file.exists()) ? new Response(file) : notFound()
        },
    })
}

/** Leaves installed packages and earlier results out of the fixture copy. */
const fixtureFile = (source: string): boolean =>
    !['node_modules', 'test-results', 'playwright-report'].includes(
        basename(source),
    )

export async function playgroundE2e(
    options: PlaygroundE2eOptions,
): Promise<void> {
    const work = mkdtempSync(join(tmpdir(), 'rentnerpdf-playground-e2e-'))
    const env = process.env
    let site: Server<undefined> | undefined
    let dev: ChildProcess | undefined
    try {
        // The static build first: the development server rebuilds the same
        // output folder for development.
        await run('bun', ['scripts/playground.ts'], root, env)
        const files = join(work, 'site')
        cpSync(join(root, 'web/playground/dist'), join(files, basePath), {
            recursive: true,
        })
        const project = join(work, 'fixture')
        cpSync(fixture, project, { recursive: true, filter: fixtureFile })
        await run('bun', ['install', '--frozen-lockfile'], project, env)
        const playwright = join(project, 'node_modules/@playwright/test/cli.js')
        await run(
            'node',
            [join(project, 'node_modules/typescript/bin/tsc'), '--noEmit'],
            project,
            env,
        )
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

        site = serveStatic(files, 0)
        const staticUrl = `http://127.0.0.1:${site.port}${basePath}`
        const devPort = await freePort()
        const devUrl = `http://127.0.0.1:${devPort}/`
        const app = join(project, 'app')
        dev = spawn(
            'bun',
            [
                'scripts/playground.ts',
                '--dev',
                '--port',
                String(devPort),
                '--file',
                join(app, 'src/invoice.tsx'),
            ],
            { cwd: root, env, stdio: 'inherit' },
        )
        await waitForServer(devUrl, dev, 120_000)

        try {
            await run(
                'node',
                [
                    playwright,
                    'test',
                    ...options.browsers.flatMap((name) => [
                        `--project=static-${name}`,
                        `--project=dev-${name}`,
                    ]),
                ],
                project,
                {
                    ...env,
                    STATIC_URL: staticUrl,
                    DEV_URL: devUrl,
                    APP_DIR: app,
                },
            )
        } finally {
            const results = join(project, 'test-results')
            if (options.artifacts !== undefined && existsSync(results))
                cpSync(results, options.artifacts, { recursive: true })
        }
    } finally {
        if (dev !== undefined) await stopProcess(dev)
        await site?.stop(true)
        rmSync(work, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await playgroundE2e(parsePlaygroundOptions(process.argv.slice(2)))
