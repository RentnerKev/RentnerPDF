import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { Server } from 'bun'
import {
    installBrowsers,
    parseBrowserSelection,
    runPlaywright,
} from './lib/playwright.ts'
import {
    freePort,
    run,
    stopProcess,
    waitForServer,
} from '../../../scripts/lib/process.ts'
import { isMain } from '../../../scripts/lib/runtime.ts'
import type { BrowserSelection } from './lib/Types/playwright.types.ts'

// Playground end-to-end check (#81): runs the Playwright tests of
// tests/e2e/fixtures/playground in Chromium and Firefox against
// - the static build (`bun run playground:build`) behind a plain file
//   server below a subpath, as a static host would serve it: the editor's
//   source is transpiled in the browser, and problems name its lines,
// - and the development server (`bun run playground:dev`) previewing the
//   fixture app's own document file: it re-renders after changes on disk,
//   and problems name the app's files and lines.

type PlaygroundE2eOptions = BrowserSelection

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, 'tests/e2e/fixtures/playground')

/** The subpath of the static build, as on a project page. */
export const basePath = '/RentnerPDF/'

export function parsePlaygroundOptions(
    args: readonly string[],
): PlaygroundE2eOptions {
    return parseBrowserSelection(args)
}

function notFound(): Response {
    return new Response('Not found', { status: 404 })
}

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
function fixtureFile(source: string): boolean {
    return !['node_modules', 'test-results', 'playwright-report'].includes(
        basename(source),
    )
}

async function playgroundE2e(options: PlaygroundE2eOptions): Promise<void> {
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
        await installBrowsers(playwright, options, project, env)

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

        await runPlaywright({
            playwright,
            project,
            projects: options.browsers.flatMap((name) => [
                `static-${name}`,
                `dev-${name}`,
            ]),
            env: {
                ...env,
                STATIC_URL: staticUrl,
                DEV_URL: devUrl,
                APP_DIR: app,
            },
            artifacts: options.artifacts,
        })
    } finally {
        if (dev !== undefined) await stopProcess(dev)
        await site?.stop(true)
        rmSync(work, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url))
    await playgroundE2e(parsePlaygroundOptions(process.argv.slice(2)))
