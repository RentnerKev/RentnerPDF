import { copyFile, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { dictionaryFiles } from '../web/src/wasm/dictionaries.ts'
import {
    browserBinary,
    cargoMessages,
    collectCargoInputs,
    imagesBinary,
    invoiceBinary,
    layoutBinary,
    remapStandardLibrary,
    securityBinary,
    sha256,
    viewerBinary,
    wasmTarget,
    writeCargoInputs,
    writerBinary,
} from './engine-inputs.ts'
import { packDictionary } from './lib/pack-dictionary.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const core = resolve(root, 'core')
const debug = process.argv.includes('--debug')
const remap = remapStandardLibrary(core)

/** Runs one Cargo build. `args` end with the flags for rustc. */
async function compile(label: string, args: readonly string[]) {
    const command = [
        'cargo',
        'rustc',
        '--locked',
        ...(debug ? [] : ['--profile', 'wasm-release']),
        '--lib',
        '--crate-type',
        'cdylib',
        '--target',
        wasmTarget,
        cargoMessages,
        ...args,
        remap,
    ]
    const proc = Bun.spawn(command, {
        cwd: core,
        stdin: 'ignore',
        stdout: 'pipe',
        stderr: 'pipe',
    })
    const [stdout, stderr, exitCode] = await Promise.all([
        new Response(proc.stdout).text(),
        new Response(proc.stderr).text(),
        proc.exited,
    ])
    if (stderr.length > 0) process.stderr.write(stderr)
    if (exitCode !== 0)
        throw new Error(
            `Cargo build (${label}) failed with exit code ${exitCode}`,
        )
    return collectCargoInputs(core, stdout)
}

async function bundle(entry: string) {
    const result = await Bun.build({
        entrypoints: [resolve(root, 'web/src', entry)],
        target: 'browser',
        format: 'esm',
        minify: !debug,
    })
    const [file] = result.outputs
    if (
        !result.success ||
        result.outputs.length !== 1 ||
        file?.kind !== 'entry-point'
    )
        throw new Error(`Expected one WebAssembly bundle for ${entry}`, {
            cause: result.logs,
        })
    return file
}

// In a clean checkout, parallel Cargo processes race to create core/target and
// sometimes fail to create the nested directories. Create it before they start.
await mkdir(resolve(core, 'target'), { recursive: true })

// Keep each cdylib in its own target directory so all WebAssembly
// binaries and both browser JS bundles build concurrently without contention.
const viewerArgs = [
    '--no-default-features',
    '--features',
    'viewer',
    '--target-dir',
]
// The PDF reader is on the first-page path. Its release binary is as small as
// the compiler can make it, so the functions that draw the text ask for their
// inlining themselves. The layout keeps the normal optimization.
// The invoice reader loads on first use; it is optimized for size too.
// So do the image decoders, the decryption and the writer of the viewer.
// Browsers download their engine, so it is optimized for size and leaves out
// the dictionaries, which most documents do not need. Servers keep the other.
const [
    engine,
    browser,
    viewer,
    layout,
    images,
    security,
    writer,
    invoice,
    facade,
    viewerWorker,
    renderWorker,
] = await Promise.all([
    compile('engine', ['--', '--cfg', 'rentnerpdf_wasm']),
    compile('browser', [
        '--no-default-features',
        '--features',
        'live-preview',
        '--target-dir',
        'target/browser',
        '--',
        '--cfg',
        'rentnerpdf_wasm',
        ...(debug ? [] : ['-Copt-level=s']),
    ]),
    compile('viewer', [
        ...viewerArgs,
        'target/viewer',
        '--',
        '--cfg',
        'rentnerpdf_host_images',
        ...(debug ? [] : ['-Copt-level=z']),
    ]),
    compile('viewer-layout', [
        ...viewerArgs,
        'target/viewer-layout',
        '--',
        '--cfg',
        'rentnerpdf_layout_viewer',
    ]),
    // Scans decode megapixels: speed counts more than size.
    compile('viewer-images', [
        ...viewerArgs,
        'target/viewer-images',
        '--',
        '--cfg',
        'rentnerpdf_viewer_images',
    ]),
    compile('viewer-security', [
        ...viewerArgs,
        'target/viewer-security',
        '--',
        '--cfg',
        'rentnerpdf_viewer_security',
        ...(debug ? [] : ['-Copt-level=s']),
    ]),
    compile('viewer-writer', [
        ...viewerArgs,
        'target/viewer-writer',
        '--',
        '--cfg',
        'rentnerpdf_host_images',
        '--cfg',
        'rentnerpdf_viewer_writer',
        ...(debug ? [] : ['-Copt-level=s']),
    ]),
    compile('invoice', [
        '--no-default-features',
        '--target-dir',
        'target/invoice',
        '--',
        '--cfg',
        'rentnerpdf_invoice',
        ...(debug ? [] : ['-Copt-level=s']),
    ]),
    bundle('wasm/abi.ts'),
    bundle('viewer/worker.ts'),
    bundle('worker/render-worker.ts'),
])

const output = resolve(root, 'web/src/wasm/pkg')
await rm(output, { recursive: true, force: true })
await mkdir(output, { recursive: true })
const lockSha256 = sha256(join(core, 'Cargo.lock'))
const binaries = [
    ['rentnerpdf_wasm_bg.wasm', engine],
    [browserBinary, browser],
    [viewerBinary, viewer],
    [layoutBinary, layout],
    [imagesBinary, images],
    [securityBinary, security],
    [writerBinary, writer],
    [invoiceBinary, invoice],
] as const
await Promise.all([
    Bun.write(resolve(output, 'rentnerpdf_wasm.js'), facade),
    Bun.write(resolve(output, 'rentnerpdf_viewer.js'), viewerWorker),
    Bun.write(resolve(output, 'rentnerpdf_worker.js'), renderWorker),
    ...dictionaryFiles.map((file) =>
        Bun.write(resolve(output, file), packDictionary(core, file)),
    ),
    ...binaries.map(async ([file, inputs]) => {
        const binary = resolve(output, file)
        await copyFile(inputs.binary, binary)
        writeCargoInputs(core, output, inputs, binary, lockSha256)
    }),
])
