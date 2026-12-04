import { spawn } from 'node:child_process'
import { readFileSync, rmSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import { freePort, run, stopProcess, waitForServer } from '../lib/process.ts'
import { isMain } from '../lib/runtime.ts'
import { checkPdf } from './framework-smoke.ts'
import { installFixture, stagePackages } from './staged-fixture.ts'
import { megabytes, outputFiles, type OutputFile } from './traced-package.ts'

// Cloudflare Workers consumer check (#82): installs the staged packages
// from the local registry into the Workers fixture, typechecks it,
// bundles it with Wrangler (`wrangler deploy --dry-run`) and runs it in
// local workerd (`wrangler dev`), checking that
// - Wrangler resolves the `workerd` entry, which bundles the WebAssembly
//   engine as a compiled module and the imported fonts as Data modules,
// - the compressed upload stays within the Workers size limits,
// - the invoice route renders two pages on the WebAssembly engine,
// - createEngine() without fonts explains what a Worker must pass.

export interface WorkerdSmokeOptions {
    index: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, '.github/fixtures/cloudflare-workers')

export function parseWorkerdOptions(
    args: readonly string[],
): WorkerdSmokeOptions {
    const index = args[args.indexOf('--index') + 1]
    return {
        index: resolve(
            args.includes('--index') && index !== undefined
                ? index
                : 'packages/index.json',
        ),
    }
}

/**
 * Cloudflare's limits for a Worker's compressed upload, by plan
 * (developers.cloudflare.com/workers/platform/limits/#worker-size).
 */
export const workerSizeLimits = {
    free: 3 * 1024 * 1024,
    paid: 10 * 1024 * 1024,
} as const

/** What a Worker upload holds and its size. */
export interface WorkerUpload {
    /** The modules next to the entry, without Wrangler's content hashes. */
    readonly modules: string[]
    readonly bytes: number
    /** The size compressed with gzip, which the limits apply to. */
    readonly gzipBytes: number
}

/** Wrangler names extra modules `<sha1>-<file name>`. */
const hashedModule = /^[\da-f]{40}-(.+)$/

/**
 * Measures the files Wrangler would upload (its `--outdir` without source
 * maps and its README) and checks that the bundle holds the WebAssembly
 * engine and only the fonts the Worker imports.
 */
export function checkWorkerUpload(
    files: readonly OutputFile[],
    read: (path: string) => Uint8Array,
): WorkerUpload {
    const uploaded = files.filter(
        ({ path }) => !path.endsWith('.map') && basename(path) !== 'README.md',
    )
    const modules = uploaded
        .flatMap(({ path }) => hashedModule.exec(basename(path))?.[1] ?? [])
        .toSorted()
    const expected = [
        'NotoSans-Bold.ttf',
        'NotoSans-Regular.ttf',
        'rentnerpdf_wasm_bg.wasm',
    ]
    if (modules.join() !== expected.join())
        throw new Error(
            `The Worker bundles the modules ${modules.join(', ')}; expected ${expected.join(', ')}`,
        )
    return {
        modules,
        bytes: uploaded.reduce((sum, { size }) => sum + size, 0),
        gzipBytes: uploaded.reduce(
            (sum, { path }) => sum + gzipSync(read(path)).length,
            0,
        ),
    }
}

/** The explanation of the `workerd` entry's createEngine() without fonts. */
const defaultFontMessage = 'a Worker cannot read the bundled fonts'

/** Runs the Worker in local workerd and checks its routes. */
async function serveWorker(
    project: string,
    wrangler: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    const [port, inspector] = [await freePort(), await freePort()]
    const child = spawn(
        'node',
        [
            wrangler,
            'dev',
            '--ip',
            '127.0.0.1',
            '--port',
            String(port),
            '--inspector-port',
            String(inspector),
            '--show-interactive-dev-session=false',
        ],
        { cwd: project, env, stdio: 'inherit' },
    )
    try {
        const origin = `http://127.0.0.1:${port}`
        await waitForServer(`${origin}/`, child, 120_000)
        await checkPdf(
            `${origin}/invoice.pdf`,
            2,
            'Cloudflare Workers: invoice with Data module fonts',
            'wasm',
        )
        const response = await fetch(`${origin}/default-font`, {
            signal: AbortSignal.timeout(30_000),
        })
        const text = await response.text()
        if (response.status !== 200 || !text.includes(defaultFontMessage))
            throw new Error(
                `createEngine() without fonts: status ${response.status}, ${text.slice(0, 300)}`,
            )
        console.log(
            'ok: Cloudflare Workers: createEngine() without fonts explains them',
        )
    } finally {
        await stopProcess(child)
    }
}

export async function workerdSmoke(
    options: WorkerdSmokeOptions,
): Promise<void> {
    const staged = await stagePackages(options.index)
    let project: string | undefined
    try {
        project = await installFixture(fixture, staged, ['dist', '.wrangler'])
        const env: NodeJS.ProcessEnv = {
            ...staged.env,
            WRANGLER_SEND_METRICS: 'false',
        }
        await run(
            'bun',
            [join(project, 'node_modules/typescript/bin/tsc'), '--noEmit'],
            project,
            env,
        )
        const wrangler = join(project, 'node_modules/wrangler/bin/wrangler.js')
        const outdir = join(project, 'dist')
        await run(
            'node',
            [wrangler, 'deploy', '--dry-run', '--outdir', outdir],
            project,
            env,
        )
        const upload = checkWorkerUpload(outputFiles(outdir), (path) =>
            readFileSync(path),
        )
        if (upload.gzipBytes > workerSizeLimits.paid)
            throw new Error(
                `The Worker takes ${megabytes(upload.gzipBytes)} compressed, above the paid plan's ${megabytes(workerSizeLimits.paid)}`,
            )
        const plan =
            upload.gzipBytes > workerSizeLimits.free
                ? `above the free plan's ${megabytes(workerSizeLimits.free)}, within the paid plan's`
                : 'within the free plan'
        console.log(
            `ok: Worker bundle with ${upload.modules.join(', ')}: ${megabytes(upload.bytes)}, ${megabytes(upload.gzipBytes)} compressed (${plan})`,
        )
        await serveWorker(project, wrangler, env)
    } finally {
        await staged.close()
        if (project !== undefined)
            rmSync(project, { recursive: true, force: true })
    }
}

if (isMain(import.meta.url)) {
    await workerdSmoke(parseWorkerdOptions(process.argv.slice(2)))
}
