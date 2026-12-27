import { readFileSync, rmSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import { flagValue } from '../../../scripts/lib/args.ts'
import { freePort, run, withServer } from '../../../scripts/lib/process.ts'
import { isMain } from '../../../scripts/lib/runtime.ts'
import { checkPdf, checkPdfResponse } from './framework-smoke.ts'
import { installFixture, stagePackages } from './staged-fixture.ts'
import { megabytes, outputFiles, type OutputFile } from './traced-package.ts'

// Cloudflare Workers consumer check (#82): installs the staged packages
// from the local registry into the Workers fixture, typechecks it,
// bundles it with Wrangler (`wrangler deploy --dry-run`) and runs it in
// local workerd (`wrangler dev`), checking that
// - Wrangler resolves the `workerd` entry, which bundles the WebAssembly
//   engine as a compiled module and the imported fonts as Data modules,
// - the uncompressed bundle stays within the Workers size limit,
// - the invoice route renders two pages on the WebAssembly engine,
// - renderXmlInvoice() reads invoice XML with the bundled reader and renders
//   its view without embedding the XML,
// - invoiceToXml() validates the XML it writes with the bundled invoice
//   module at once, with the full rules,
// - getInvoiceFile(), exportPages() and mergePdfs() of the root API work
//   without the bundled fonts,
// - createEngine() without fonts explains what a Worker must pass.

interface WorkerdSmokeOptions {
    index: string
}

const root = fileURLToPath(new URL('../../../', import.meta.url))
const fixture = join(root, 'tests/e2e/fixtures/cloudflare-workers')

export function parseWorkerdOptions(
    args: readonly string[],
): WorkerdSmokeOptions {
    return {
        index: resolve(flagValue(args, '--index') ?? 'packages/index.json'),
    }
}

/**
 * Cloudflare's uncompressed Worker bundle limit, for both plans
 * (developers.cloudflare.com/workers/platform/limits/#worker-size).
 */
const workerSizeLimit = 64 * 1024 * 1024

/** What a Worker upload holds and its size. */
interface WorkerUpload {
    /** The modules next to the entry, without Wrangler's content hashes. */
    readonly modules: string[]
    readonly bytes: number
    /** The size compressed with gzip, reported for reference. */
    readonly gzipBytes: number
}

/** Wrangler names extra modules `<sha1>-<file name>`. */
const hashedModule = /^[\da-f]{40}-(.+)$/

/**
 * Measures the files Wrangler would upload (its `--outdir` without source
 * maps and its README) and checks that the bundle holds the WebAssembly
 * engine and only the fonts the Worker imports and fits the size limit.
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
        'rentnerpdf_invoice.wasm',
        'rentnerpdf_wasm_bg.wasm',
    ]
    if (modules.join() !== expected.join())
        throw new Error(
            `The Worker bundles the modules ${modules.join(', ')}; expected ${expected.join(', ')}`,
        )
    const bytes = uploaded.reduce((sum, { size }) => sum + size, 0)
    if (bytes > workerSizeLimit)
        throw new Error(
            `The uncompressed Worker bundle is ${bytes} bytes, above the 64 MiB limit`,
        )
    return {
        modules,
        bytes,
        gzipBytes: uploaded.reduce(
            (sum, { path }) => sum + gzipSync(read(path)).length,
            0,
        ),
    }
}

/** The explanation of the `workerd` entry's createEngine() without fonts. */
const defaultFontMessage = 'a Worker cannot read the bundled fonts'

/** The PDF view of the Worker's invoice XML. */
async function checkXmlInvoice(origin: string): Promise<void> {
    const response = await fetch(`${origin}/xml-invoice.pdf`, {
        signal: AbortSignal.timeout(120_000),
    })
    const text = new TextDecoder('latin1').decode(await response.arrayBuffer())
    const problems = [
        response.status === 200 ? '' : `status ${response.status}`,
        text.startsWith('%PDF-') ? '' : 'no %PDF- header',
        response.headers.get('x-pdf-backend') === 'wasm'
            ? ''
            : `backend ${response.headers.get('x-pdf-backend')}`,
        text.includes('/Title(Invoice RE-1002)') ? '' : 'no title',
        text.includes('/EmbeddedFiles') ? 'embedded files' : '',
    ].filter(Boolean)
    if (problems.length > 0)
        throw new Error(
            `Cloudflare Workers: renderXmlInvoice(): ${problems.join(', ')}\n${text.slice(0, 600)}`,
        )
    console.log('ok: Cloudflare Workers: renderXmlInvoice() renders the view')
}

/** invoiceToXml() validates with the bundled invoice module, synchronously. */
async function checkGeneratedInvoice(origin: string): Promise<void> {
    const response = await fetch(`${origin}/generated-invoice`, {
        signal: AbortSignal.timeout(30_000),
    })
    const text = await response.text()
    const expected = JSON.stringify({
        valid: true,
        invalid: 'INVOICE_INVALID BR-CL-14 full',
    })
    if (response.status !== 200 || text !== expected)
        throw new Error(
            `Cloudflare Workers: invoiceToXml(): status ${response.status}, ${text.slice(0, 300)}`,
        )
    console.log(
        'ok: Cloudflare Workers: invoiceToXml() checks the full rules at once',
    )
}

/** The root functions on existing PDFs, which need no fonts. */
async function checkInvoiceFile(origin: string): Promise<void> {
    const response = await fetch(`${origin}/invoice-file`, {
        signal: AbortSignal.timeout(60_000),
    })
    const text = await response.text()
    const expected = JSON.stringify({
        invoice: ['factur-x.xml', '<Invoice/>'],
        exported: true,
        merged: true,
    })
    if (response.status !== 200 || text !== expected)
        throw new Error(
            `Cloudflare Workers: getInvoiceFile(), exportPages(), mergePdfs(): status ${response.status}, ${text.slice(0, 300)}`,
        )
    console.log(
        'ok: Cloudflare Workers: getInvoiceFile(), exportPages() and mergePdfs() need no fonts',
    )
}

/** Runs the Worker in local workerd and checks its routes. */
async function serveWorker(
    project: string,
    wrangler: string,
    env: NodeJS.ProcessEnv,
): Promise<void> {
    const [port, inspector] = [await freePort(), await freePort()]
    await withServer(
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
        project,
        env,
        port,
        async (origin) => {
            await checkPdf(
                `${origin}/invoice.pdf`,
                2,
                'Cloudflare Workers: invoice with Data module fonts',
                'wasm',
            )
            await checkPdfResponse(
                `${origin}/answer.pdf`,
                'RE-1001.pdf',
                'Cloudflare Workers: pdfResponse()',
            )
            await checkXmlInvoice(origin)
            await checkGeneratedInvoice(origin)
            await checkInvoiceFile(origin)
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
        },
    )
}

async function workerdSmoke(options: WorkerdSmokeOptions): Promise<void> {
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
        console.log(
            `ok: Worker bundle with ${upload.modules.join(', ')}: ${megabytes(upload.bytes)} uncompressed, ${megabytes(upload.gzipBytes)} gzip`,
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
